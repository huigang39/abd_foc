#include <winsock2.h>
#include <windows.h>

#include "capture_guard.h"
#include "ethercattype.h"
#include "nicdrv.h"
#include "osal.h"
#include "osal_win32.h"
#include "oshw.h"
#include <Win32-Extensions.h>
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
static LARGE_INTEGER g_qpc_freq;
static INIT_ONCE g_qpc_once = INIT_ONCE_STATIC_INIT;

static BOOL CALLBACK init_qpc(PINIT_ONCE init, PVOID arg, PVOID *ctx) {
    (void)init;
    (void)arg;
    (void)ctx;
    if (!QueryPerformanceFrequency(&g_qpc_freq) || g_qpc_freq.QuadPart <= 0) {
        g_qpc_freq.QuadPart = 10000000ll;
    }
    return TRUE;
}

static uint64_t qpc_now_us(void) {
    InitOnceExecuteOnce(&g_qpc_once, init_qpc, NULL, NULL);
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    return (uint64_t)((now.QuadPart * 1000000ll) / g_qpc_freq.QuadPart);
}

static void qpc_spin_us(uint64_t spin_us) {
    InitOnceExecuteOnce(&g_qpc_once, init_qpc, NULL, NULL);
    LARGE_INTEGER start, cur;
    QueryPerformanceCounter(&start);
    LONGLONG delta = (LONGLONG)((spin_us * (uint64_t)g_qpc_freq.QuadPart) / 1000000ull);
    if (delta < 1)
        delta = 1;
    do {
        YieldProcessor();
        QueryPerformanceCounter(&cur);
    } while ((cur.QuadPart - start.QuadPart) < delta);
}

static void ecx_clear_rxbufstat(int *rxbufstat) {
    for (int i = 0; i < EC_MAXBUF; i++) {
        rxbufstat[i] = EC_BUF_EMPTY;
    }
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
        InitializeCriticalSection(&(port->getindex_mutex));
        InitializeCriticalSection(&(port->tx_mutex));
        InitializeCriticalSection(&(port->rx_mutex));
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
    }

    *psock = pcap_open(ifname,
                       2048,
                       PCAP_OPENFLAG_PROMISCUOUS | PCAP_OPENFLAG_MAX_RESPONSIVENESS |
                           PCAP_OPENFLAG_NOCAPTURE_LOCAL,
                       -1,
                       NULL,
                       errbuf);
    if (*psock == NULL) {
        return 0;
    }

    for (int i = 0; i < EC_MAXBUF; i++) {
        ec_setupheader(&(port->txbuf[i]));
        port->rxbufstat[i] = EC_BUF_EMPTY;
    }
    ec_setupheader(&(port->txbuf2));
    return 1;
}

int ecx_closenic(ecx_portt *port) {
    if (port->sockhandle != NULL) {
        DeleteCriticalSection(&(port->getindex_mutex));
        DeleteCriticalSection(&(port->tx_mutex));
        DeleteCriticalSection(&(port->rx_mutex));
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
    EnterCriticalSection(&(port->getindex_mutex));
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
    LeaveCriticalSection(&(port->getindex_mutex));
    return idx;
}

void ecx_setbufstat(ecx_portt *port, int idx, int bufstat) {
    port->rxbufstat[idx] = bufstat;
    if (port->redstate != ECT_RED_NONE)
        port->redport->rxbufstat[idx] = bufstat;
}

int ecx_outframe(ecx_portt *port, int idx, int stacknumber) {
    ec_stackT *stack = !stacknumber ? &(port->stack) : &(port->redport->stack);
    int lp = (*stack->txbuflength)[idx];
    (*stack->rxbufstat)[idx] = EC_BUF_TX;
    int rval = pcap_sendpacket(*stack->sock, (*stack->txbuf)[idx], lp);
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
        EnterCriticalSection(&(port->tx_mutex));
        ehp = (ec_etherheadert *)&(port->txbuf2);
        datagram_p = (ec_comt *)&(port->txbuf2[ETH_HEADERSIZE]);
        datagram_p->index = (uint8)idx;
        ehp->sa1 = htons(secMAC[1]);
        port->redport->rxbufstat[idx] = EC_BUF_TX;
        if (pcap_sendpacket(port->redport->sockhandle,
                            (const u_char *)&(port->txbuf2),
                            port->txbuflength2) == PCAP_ERROR) {
            port->redport->rxbufstat[idx] = EC_BUF_EMPTY;
        }
        LeaveCriticalSection(&(port->tx_mutex));
    }
    return rval;
}

static int poll_pcap_direct(ecx_portt *port, ec_stackT *stack, int idx) {
    struct pcap_pkthdr *header = NULL;
    const u_char *pkt_data = NULL;
    int res = pcap_next_ex(*stack->sock, &header, &pkt_data);
    if (res <= 0 || !header || !pkt_data || header->caplen < ETH_HEADERSIZE + 2) {
        port->tempinbufs = 0;
        return EC_NOFRAME;
    }
    size_t len = (size_t)header->caplen;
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
        return poll_pcap_direct(port, stack, idx);
    }
    EnterCriticalSection(&(port->rx_mutex));
    int rval = poll_pcap_direct(port, stack, idx);
    LeaveCriticalSection(&(port->rx_mutex));
    return rval;
}

static void
ecx_wait_rx_event(ecx_portt *port, osal_timert *timer, int primary_empty, int secondary_empty) {
    struct timeval now;
    HANDLE events[2];
    DWORD count = 0;
    int64 remaining;

    osal_getrelativetime(&now, NULL);
    remaining = ((int64)timer->stop_time.sec - now.tv_sec) * 1000000 +
                (int64)timer->stop_time.usec - now.tv_usec;
    if (remaining < 1500)
        return;
    if (primary_empty) {
        HANDLE event = pcap_getevent(port->sockhandle);
        if (event && event != INVALID_HANDLE_VALUE)
            events[count++] = event;
    }
    if (secondary_empty) {
        HANDLE event = pcap_getevent(port->redport->sockhandle);
        if (event && event != INVALID_HANDLE_VALUE)
            events[count++] = event;
    }
    if (count)
        WaitForMultipleObjects(count, events, FALSE, 1);
    else
        qpc_spin_us(3);
}

static int ecx_waitinframe_red(ecx_portt *port, int idx, osal_timert *timer) {
    osal_timert timer2;
    int wkc = EC_NOFRAME;
    int wkc2 = (port->redstate == ECT_RED_NONE) ? 0 : EC_NOFRAME;
    int primrx, secrx;
    uint64_t wait_started_us = qpc_now_us();

    do {
        if (wkc <= EC_NOFRAME)
            wkc = ecx_inframe(port, idx, 0);
        if (port->redstate != ECT_RED_NONE && wkc2 <= EC_NOFRAME)
            wkc2 = ecx_inframe(port, idx, 1);
        if ((wkc == EC_NOFRAME || wkc2 == EC_NOFRAME) && wkc != EC_OTHERFRAME &&
            wkc2 != EC_OTHERFRAME && !ethercat_capture_conflict()) {
            uint64_t elapsed = qpc_now_us() - wait_started_us;
            if (elapsed < 600ull) {
                qpc_spin_us(2);
            } else if (elapsed < 1800ull) {
                qpc_spin_us(6);
            } else {
                ecx_wait_rx_event(port,
                                  timer,
                                  wkc == EC_NOFRAME,
                                  port->redstate != ECT_RED_NONE && wkc2 == EC_NOFRAME);
                qpc_spin_us(2);
            }
        }
    } while (((wkc <= EC_NOFRAME) || (wkc2 <= EC_NOFRAME)) && !ethercat_capture_conflict() &&
             !osal_timer_is_expired(timer));

    for (int remaining = EC_MAXBUF; wkc <= EC_NOFRAME && remaining > 0; --remaining) {
        wkc = ecx_inframe(port, idx, 0);
        if (wkc == EC_NOFRAME)
            break;
    }
    if (port->redstate != ECT_RED_NONE) {
        for (int remaining = EC_MAXBUF; wkc2 <= EC_NOFRAME && remaining > 0; --remaining) {
            wkc2 = ecx_inframe(port, idx, 1);
            if (wkc2 == EC_NOFRAME)
                break;
        }
    }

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
                    qpc_spin_us(2);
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
    } while ((wkc <= EC_NOFRAME) && !ethercat_capture_conflict() &&
             !osal_timer_is_expired(&timer1));
    return wkc;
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
