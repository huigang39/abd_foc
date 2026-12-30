#include "capture_guard.h"
#include "ethercattype.h"
#include "nicdrv.h"
#include "osal.h"
#include "oshw.h"
#include "traffic_guard.h"

#include <arpa/inet.h>
#include <fcntl.h>
#include <mach/mach_time.h>
#include <pcap/pcap.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

enum {
    ECT_RED_NONE,
    ECT_RED_DOUBLE
};

const uint16 priMAC[3] = {0x0101, 0x0101, 0x0101};
const uint16 secMAC[3] = {0x0404, 0x0404, 0x0404};

#define RX_PRIM priMAC[1]
#define RX_SEC secMAC[1]

static char errbuf[PCAP_ERRBUF_SIZE];
static EthercatTrafficGuard g_traffic;
static uint64_t g_sent;
static uint64_t g_received;
static int g_failure;
static char g_last_error[PCAP_ERRBUF_SIZE];
static mach_timebase_info_data_t g_tb;
static pthread_once_t g_tb_once = PTHREAD_ONCE_INIT;

static void init_timebase(void) {
    if (mach_timebase_info(&g_tb) != KERN_SUCCESS || g_tb.numer == 0 || g_tb.denom == 0) {
        g_tb.numer = 1;
        g_tb.denom = 1;
    }
}

static inline void cpu_relax_pause(void) {
#if defined(__x86_64__) || defined(__i386__)
    __builtin_ia32_pause();
#elif defined(__aarch64__) || defined(__arm__)
    __asm__ __volatile__("yield" ::: "memory");
#else
    __asm__ __volatile__("" ::: "memory");
#endif
}

static uint64_t monotonic_ns(void) {
    pthread_once(&g_tb_once, init_timebase);
    uint64_t ticks = mach_absolute_time();
    return (ticks / (uint64_t)g_tb.denom) * (uint64_t)g_tb.numer +
           ((ticks % (uint64_t)g_tb.denom) * (uint64_t)g_tb.numer) / (uint64_t)g_tb.denom;
}

static void spin_backoff_ns(uint64_t delay_ns) {
    uint64_t target = monotonic_ns() + delay_ns;
    while (monotonic_ns() < target) {
        cpu_relax_pause();
    }
}

static void ecx_clear_rxbufstat(int *rxbufstat) {
    for (int i = 0; i < EC_MAXBUF; i++) {
        rxbufstat[i] = EC_BUF_EMPTY;
    }
}

static pcap_t *open_bpf_immediate(const char *ifname) {
    errbuf[0] = 0;
    pcap_t *p = pcap_create(ifname, errbuf);
    if (!p) {
        snprintf(g_last_error, sizeof(g_last_error), "%s", errbuf);
        return NULL;
    }
    (void)pcap_set_snaplen(p, 2048);
    (void)pcap_set_promisc(p, 1);
    (void)pcap_set_timeout(p, 1);
    (void)pcap_set_immediate_mode(p, 1);
    (void)pcap_set_buffer_size(p, 262144);
    int act = pcap_activate(p);
    if (act < 0) {
        snprintf(g_last_error, sizeof(g_last_error), "%s", pcap_geterr(p));
        pcap_close(p);
        return NULL;
    }
    if (pcap_setdirection(p, PCAP_D_IN) != 0) {
        snprintf(g_last_error, sizeof(g_last_error), "%s", pcap_geterr(p));
        pcap_close(p);
        return NULL;
    }
    if (pcap_setnonblock(p, 1, errbuf) != 0) {
        snprintf(g_last_error, sizeof(g_last_error), "%s", errbuf);
        pcap_close(p);
        return NULL;
    }
    struct bpf_program filter;
    if (pcap_compile(p, &filter, "ether proto 0x88a4", 1, PCAP_NETMASK_UNKNOWN) == 0) {
        int ok = pcap_setfilter(p, &filter);
        pcap_freecode(&filter);
        if (ok != 0) {
            snprintf(g_last_error, sizeof(g_last_error), "%s", pcap_geterr(p));
            pcap_close(p);
            return NULL;
        }
    }
    return p;
}

int ecx_setupnic(ecx_portt *port, const char *ifname, int secondary) {
    pcap_t **psock;

    if (secondary) {
        if (!port->redport)
            return 0;
        psock = &(port->redport->sockhandle);
        *psock = NULL;
        port->redstate = ECT_RED_DOUBLE;
        port->redport->stack.sock = &(port->redport->sockhandle);
        port->redport->stack.txbuf = &(port->txbuf);
        port->redport->stack.txbuflength = &(port->txbuflength);
        port->redport->stack.tempbuf = &(port->redport->tempinbuf);
        port->redport->stack.rxbuf = &(port->redport->rxbuf);
        port->redport->stack.rxbufstat = &(port->redport->rxbufstat);
        port->redport->stack.rxsa = &(port->redport->rxsa);
        ecx_clear_rxbufstat(&(port->redport->rxbufstat[0]));
    } else {
        pthread_mutex_init(&(port->getindex_mutex), NULL);
        pthread_mutex_init(&(port->tx_mutex), NULL);
        pthread_mutex_init(&(port->rx_mutex), NULL);
        port->sockhandle = NULL;
        port->lastidx = 0;
        port->redstate = ECT_RED_NONE;
        port->stack.sock = &(port->sockhandle);
        port->stack.txbuf = &(port->txbuf);
        port->stack.txbuflength = &(port->txbuflength);
        port->stack.tempbuf = &(port->tempinbuf);
        port->stack.rxbuf = &(port->rxbuf);
        port->stack.rxbufstat = &(port->rxbufstat);
        port->stack.rxsa = &(port->rxsa);
        ecx_clear_rxbufstat(&(port->rxbufstat[0]));
        psock = &(port->sockhandle);
        memset(&g_traffic, 0, sizeof(g_traffic));
        g_sent = 0;
        g_received = 0;
        g_failure = 0;
        g_last_error[0] = 0;
    }

    *psock = open_bpf_immediate(ifname);
    if (*psock == NULL)
        return 0;

    for (int i = 0; i < EC_MAXBUF; i++) {
        ec_setupheader(&(port->txbuf[i]));
        port->rxbufstat[i] = EC_BUF_EMPTY;
    }
    ec_setupheader(&(port->txbuf2));
    return 1;
}

int ecx_closenic(ecx_portt *port) {
    if (port->sockhandle != NULL) {
        pthread_mutex_destroy(&(port->getindex_mutex));
        pthread_mutex_destroy(&(port->tx_mutex));
        pthread_mutex_destroy(&(port->rx_mutex));
        pcap_close(port->sockhandle);
        port->sockhandle = NULL;
    }
    if ((port->redport) && (port->redport->sockhandle != NULL)) {
        pcap_close(port->redport->sockhandle);
        port->redport->sockhandle = NULL;
    }
    return 0;
}

void ec_setupheader(void *p) {
    ec_etherheadert *bp = (ec_etherheadert *)p;
    bp->da0 = htons(0xffff);
    bp->da1 = htons(0xffff);
    bp->da2 = htons(0xffff);
    bp->sa0 = htons(priMAC[0]);
    bp->sa1 = htons(priMAC[1]);
    bp->sa2 = htons(priMAC[2]);
    bp->etype = htons(ETH_P_ECAT);
}

int ecx_getindex(ecx_portt *port) {
    int idx;
    int cnt = 0;
    pthread_mutex_lock(&(port->getindex_mutex));
    idx = port->lastidx + 1;
    if (idx >= EC_MAXBUF)
        idx = 0;
    while ((port->rxbufstat[idx] != EC_BUF_EMPTY) && (cnt < EC_MAXBUF)) {
        idx++;
        cnt++;
        if (idx >= EC_MAXBUF)
            idx = 0;
    }
    port->rxbufstat[idx] = EC_BUF_ALLOC;
    if (port->redstate != ECT_RED_NONE)
        port->redport->rxbufstat[idx] = EC_BUF_ALLOC;
    port->lastidx = idx;
    pthread_mutex_unlock(&(port->getindex_mutex));
    return idx;
}

void ecx_setbufstat(ecx_portt *port, int idx, int bufstat) {
    port->rxbufstat[idx] = bufstat;
    if (port->redstate != ECT_RED_NONE)
        port->redport->rxbufstat[idx] = bufstat;
}

static int send_bpf_frame(pcap_t *p, const uint8_t *data, int lp) {
    if (g_traffic.conflict || !p || !data || lp <= 0)
        return PCAP_ERROR;
    ethercat_traffic_record_sent(&g_traffic, data, (size_t)lp);
    int rval = pcap_sendpacket(p, data, lp);
    if (rval == 0) {
        g_sent++;
    } else {
        g_failure = 2;
        snprintf(g_last_error, sizeof(g_last_error), "%s", pcap_geterr(p));
    }
    return rval;
}

int ecx_outframe(ecx_portt *port, int idx, int stacknumber) {
    ec_stackT *stack = !stacknumber ? &(port->stack) : &(port->redport->stack);
    int lp = (*stack->txbuflength)[idx];
    (*stack->rxbufstat)[idx] = EC_BUF_TX;
    int rval = send_bpf_frame(*stack->sock, (*stack->txbuf)[idx], lp);
    if (rval == PCAP_ERROR) {
        (*stack->rxbufstat)[idx] = EC_BUF_EMPTY;
    }
    return rval;
}

int ecx_outframe_red(ecx_portt *port, int idx) {
    ec_comt *datagram_p;
    ec_etherheadert *ehp;
    int rval;

    ehp = (ec_etherheadert *)&(port->txbuf[idx]);
    ehp->sa1 = htons(priMAC[1]);
    rval = ecx_outframe(port, idx, 0);
    if (port->redstate != ECT_RED_NONE) {
        pthread_mutex_lock(&(port->tx_mutex));
        ehp = (ec_etherheadert *)&(port->txbuf2);
        datagram_p = (ec_comt *)&(port->txbuf2[ETH_HEADERSIZE]);
        datagram_p->index = (uint8)idx;
        ehp->sa1 = htons(secMAC[1]);
        port->redport->rxbufstat[idx] = EC_BUF_TX;
        if (send_bpf_frame(port->redport->sockhandle,
                           (const uint8_t *)&(port->txbuf2),
                           port->txbuflength2) == PCAP_ERROR) {
            port->redport->rxbufstat[idx] = EC_BUF_EMPTY;
        }
        pthread_mutex_unlock(&(port->tx_mutex));
    }
    return rval;
}

static int poll_bpf_direct(ecx_portt *port, ec_stackT *stack, int idx) {
    if (g_failure || !(*stack->sock))
        return EC_NOFRAME;
    struct pcap_pkthdr *header = NULL;
    const u_char *pkt_data = NULL;
    int res = pcap_next_ex(*stack->sock, &header, &pkt_data);
    if (res <= 0) {
        if (res < 0) {
            g_failure = 1;
            snprintf(g_last_error, sizeof(g_last_error), "%s", pcap_geterr(*stack->sock));
        }
        port->tempinbufs = 0;
        return EC_NOFRAME;
    }
    if (!header || !pkt_data || header->caplen < ETH_HEADERSIZE + 2)
        return EC_NOFRAME;

    g_received++;
    size_t len = (size_t)header->caplen;
    if (ethercat_traffic_record_received(&g_traffic, pkt_data, len))
        return EC_NOFRAME;

    const ec_etherheadert *ehp = (const ec_etherheadert *)pkt_data;
    if (ehp->etype != htons(ETH_P_ECAT))
        return EC_OTHERFRAME;

    const ec_comt *ecp = (const ec_comt *)(pkt_data + ETH_HEADERSIZE);
    uint16 l = etohs(ecp->elength) & 0x0fff;
    int idxf = ecp->index;
    size_t payload_avail = len - ETH_HEADERSIZE;

    if (idxf == idx && idxf < EC_MAXBUF) {
        size_t want = (size_t)((*stack->txbuflength)[idx] - ETH_HEADERSIZE);
        if (want > sizeof(ec_bufT))
            want = sizeof(ec_bufT);
        if (want > payload_avail)
            want = payload_avail;
        ec_bufT *rxbuf = &(*stack->rxbuf)[idx];
        memcpy(rxbuf, pkt_data + ETH_HEADERSIZE, want);
        int rval = ((*rxbuf)[l] + ((uint16)((*rxbuf)[l + 1]) << 8));
        (*stack->rxbufstat)[idx] = EC_BUF_COMPLETE;
        (*stack->rxsa)[idx] = ntohs(ehp->sa1);
        return rval;
    }
    if (idxf < EC_MAXBUF && (*stack->rxbufstat)[idxf] == EC_BUF_TX) {
        size_t want = (size_t)((*stack->txbuflength)[idxf] - ETH_HEADERSIZE);
        if (want > sizeof(ec_bufT))
            want = sizeof(ec_bufT);
        if (want > payload_avail)
            want = payload_avail;
        ec_bufT *rxbuf = &(*stack->rxbuf)[idxf];
        memcpy(rxbuf, pkt_data + ETH_HEADERSIZE, want);
        (*stack->rxbufstat)[idxf] = EC_BUF_RCVD;
        (*stack->rxsa)[idxf] = ntohs(ehp->sa1);
    }
    return EC_OTHERFRAME;
}

int ecx_inframe(ecx_portt *port, int idx, int stacknumber) {
    ec_stackT *stack = !stacknumber ? &(port->stack) : &(port->redport->stack);
    ec_bufT *rxbuf = &(*stack->rxbuf)[idx];
    if ((idx < EC_MAXBUF) && ((*stack->rxbufstat)[idx] == EC_BUF_RCVD)) {
        uint16 l = (*rxbuf)[0] + ((uint16)((*rxbuf)[1] & 0x0f) << 8);
        int rval = ((*rxbuf)[l] + ((uint16)(*rxbuf)[l + 1] << 8));
        (*stack->rxbufstat)[idx] = EC_BUF_COMPLETE;
        return rval;
    }
    if (port->redstate == ECT_RED_NONE) {
        return poll_bpf_direct(port, stack, idx);
    }
    pthread_mutex_lock(&(port->rx_mutex));
    int rval = poll_bpf_direct(port, stack, idx);
    pthread_mutex_unlock(&(port->rx_mutex));
    return rval;
}

static int ecx_waitinframe_red(ecx_portt *port, int idx, osal_timert *timer) {
    osal_timert timer2;
    int wkc = EC_NOFRAME;
    int wkc2 = (port->redstate == ECT_RED_NONE) ? 0 : EC_NOFRAME;
    int primrx, secrx;
    unsigned empty_polls = 0;

    do {
        if (wkc <= EC_NOFRAME)
            wkc = ecx_inframe(port, idx, 0);
        if (port->redstate != ECT_RED_NONE && wkc2 <= EC_NOFRAME)
            wkc2 = ecx_inframe(port, idx, 1);
        if ((wkc == EC_NOFRAME || wkc2 == EC_NOFRAME) && wkc != EC_OTHERFRAME &&
            wkc2 != EC_OTHERFRAME && !g_traffic.conflict) {
            empty_polls++;
            spin_backoff_ns(empty_polls < 20 ? 1500ull : 2500ull);
        }
    } while (((wkc <= EC_NOFRAME) || (wkc2 <= EC_NOFRAME)) && !g_traffic.conflict &&
             !osal_timer_is_expired(timer));

    if (port->redstate != ECT_RED_NONE) {
        primrx = (wkc > EC_NOFRAME) ? port->rxsa[idx] : 0;
        secrx = (wkc2 > EC_NOFRAME) ? port->redport->rxsa[idx] : 0;
        if ((primrx == RX_SEC) && (secrx == RX_PRIM)) {
            memcpy(&(port->rxbuf[idx]),
                   &(port->redport->rxbuf[idx]),
                   (size_t)(port->txbuflength[idx] - ETH_HEADERSIZE));
            wkc = wkc2;
        }
        if (((primrx == 0) && (secrx == RX_SEC)) || ((primrx == RX_PRIM) && (secrx == RX_SEC))) {
            if ((primrx == RX_PRIM) && (secrx == RX_SEC)) {
                memcpy(&(port->txbuf[idx][ETH_HEADERSIZE]),
                       &(port->rxbuf[idx]),
                       (size_t)(port->txbuflength[idx] - ETH_HEADERSIZE));
            }
            osal_timer_start(&timer2, EC_TIMEOUTRET);
            ecx_outframe(port, idx, 1);
            do {
                wkc2 = ecx_inframe(port, idx, 1);
                if (wkc2 <= EC_NOFRAME)
                    spin_backoff_ns(1500ull);
            } while ((wkc2 <= EC_NOFRAME) && !osal_timer_is_expired(&timer2));
            if (wkc2 > EC_NOFRAME) {
                memcpy(&(port->rxbuf[idx]),
                       &(port->redport->rxbuf[idx]),
                       (size_t)(port->txbuflength[idx] - ETH_HEADERSIZE));
                wkc = wkc2;
            }
        }
    }
    return wkc;
}

int ecx_waitinframe(ecx_portt *port, int idx, int timeout) {
    osal_timert timer;
    osal_timer_start(&timer, (uint32)timeout);
    return ecx_waitinframe_red(port, idx, &timer);
}

int ecx_srconfirm(ecx_portt *port, int idx, int timeout) {
    int wkc = EC_NOFRAME;
    osal_timert timer1, timer2;
    osal_timer_start(&timer1, (uint32)timeout);
    do {
        ecx_outframe_red(port, idx);
        osal_timer_start(&timer2, (uint32)(timeout < EC_TIMEOUTRET ? timeout : EC_TIMEOUTRET));
        wkc = ecx_waitinframe_red(port, idx, &timer2);
    } while ((wkc <= EC_NOFRAME) && !g_traffic.conflict && !osal_timer_is_expired(&timer1));
    return wkc;
}

int ethercat_capture_failure(void) {
    return g_failure;
}

int ethercat_capture_conflict(void) {
    return g_traffic.conflict;
}

const char *ethercat_backend_label(void) {
    return "macOS BPF (BIOCIMMEDIATE + kernel filter)";
}

void ethercat_capture_details_primary(char *data, int capacity) {
    if (!data || capacity <= 0)
        return;
    struct pcap_stat stats;
    memset(&stats, 0, sizeof(stats));
    if (ecx_port.sockhandle && pcap_stats(ecx_port.sockhandle, &stats) == 0) {
        snprintf(data,
                 (size_t)capacity,
                 "%s sent=%llu received=%llu dropped=%u; %s",
                 ethercat_backend_label(),
                 (unsigned long long)g_sent,
                 (unsigned long long)g_received,
                 stats.ps_drop,
                 g_last_error);
    } else {
        snprintf(data,
                 (size_t)capacity,
                 "%s sent=%llu received=%llu; %s",
                 ethercat_backend_label(),
                 (unsigned long long)g_sent,
                 (unsigned long long)g_received,
                 g_last_error);
    }
}

int ethercat_capture_check_primary(unsigned listen_ms, char *detail, int capacity) {
    uint64_t deadline = monotonic_ns() + (uint64_t)listen_ms * 1000000ull;
    for (unsigned n = 0; !g_traffic.conflict && !g_failure; ++n) {
        int r = poll_bpf_direct(&ecx_port, &(ecx_port.stack), EC_MAXBUF);
        if (!listen_ms && (r == EC_NOFRAME || n >= 127))
            break;
        if (listen_ms && monotonic_ns() >= deadline)
            break;
        if (r == EC_NOFRAME)
            osal_usleep(500);
    }
    if (g_traffic.conflict) {
        snprintf(detail,
                 (size_t)capacity,
                 "External EtherCAT frame: source=%02X:%02X:%02X:%02X:%02X:%02X "
                 "command=0x%02X index=%u address=0x%04X register=0x%04X",
                 g_traffic.source[0],
                 g_traffic.source[1],
                 g_traffic.source[2],
                 g_traffic.source[3],
                 g_traffic.source[4],
                 g_traffic.source[5],
                 g_traffic.command,
                 g_traffic.index,
                 g_traffic.address,
                 g_traffic.reg);
        return -7;
    }
    if (g_failure) {
        ethercat_capture_details_primary(detail, capacity);
        return -4;
    }
    return 1;
}

#ifdef EC_VER1
int ec_setupnic(const char *ifname, int secondary) {
    return ecx_setupnic(&ecx_port, ifname, secondary);
}

int ec_closenic(void) {
    return ecx_closenic(&ecx_port);
}

int ec_getindex(void) {
    return ecx_getindex(&ecx_port);
}

void ec_setbufstat(int idx, int bufstat) {
    ecx_setbufstat(&ecx_port, idx, bufstat);
}

int ec_outframe(int idx, int stacknumber) {
    return ecx_outframe(&ecx_port, idx, stacknumber);
}

int ec_outframe_red(int idx) {
    return ecx_outframe_red(&ecx_port, idx);
}

int ec_inframe(int idx, int stacknumber) {
    return ecx_inframe(&ecx_port, idx, stacknumber);
}

int ec_waitinframe(int idx, int timeout) {
    return ecx_waitinframe(&ecx_port, idx, timeout);
}

int ec_srconfirm(int idx, int timeout) {
    return ecx_srconfirm(&ecx_port, idx, timeout);
}
#endif
