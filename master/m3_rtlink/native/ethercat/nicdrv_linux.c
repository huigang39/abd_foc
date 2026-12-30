#define _GNU_SOURCE
#include "capture_guard.h"
#include "osal.h"
#include "oshw.h"
#include "traffic_guard.h"

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/if_ether.h>
#include <linux/if_link.h>
#include <linux/if_packet.h>
#include <linux/netlink.h>
#include <linux/rtnetlink.h>
#include <net/if.h>
#include <poll.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

#if defined(__has_include)
#if __has_include(<linux/bpf.h>) && __has_include(<linux/if_xdp.h>)
#include <linux/bpf.h>
#include <linux/if_xdp.h>
#ifdef XDP_USE_NEED_WAKEUP
#define HAVE_AF_XDP 1
#endif
#endif
#endif

enum {
    ECT_RED_NONE,
    ECT_RED_DOUBLE
};

enum {
    LINUX_BACKEND_RAW = 0,
    LINUX_BACKEND_PACKET_MMAP = 1,
    LINUX_BACKEND_AF_XDP = 2
};

const uint16 priMAC[3] = {0x0101, 0x0101, 0x0101};
const uint16 secMAC[3] = {0x0404, 0x0404, 0x0404};

#define RX_PRIM priMAC[1]
#define RX_SEC secMAC[1]

#define MMAP_FRAME_SIZE 2048u
#define MMAP_BLOCK_SIZE 4096u
#define MMAP_FRAME_NR 128u
#define MMAP_BLOCK_NR ((MMAP_FRAME_SIZE * MMAP_FRAME_NR) / MMAP_BLOCK_SIZE)

#define XSK_NUM_FRAMES 256u
#define XSK_FRAME_SIZE 2048u
#define XSK_RING_SIZE 128u
#define XSK_TX_BASE 128u

typedef struct {
    int mode;
    int ifindex;
    uint8_t *mmap_base;
    size_t mmap_total;
    size_t rx_ring_bytes;
    unsigned rx_cursor;
    unsigned tx_cursor;
#ifdef HAVE_AF_XDP
    uint8_t *umem_area;
    size_t umem_size;
    uint8_t *rx_map;
    size_t rx_map_size;
    uint8_t *tx_map;
    size_t tx_map_size;
    uint8_t *fr_map;
    size_t fr_map_size;
    uint8_t *cr_map;
    size_t cr_map_size;
    uint32_t *rx_prod;
    uint32_t *rx_cons;
    struct xdp_desc *rx_descs;
    uint32_t *tx_prod;
    uint32_t *tx_cons;
    uint32_t *tx_flags;
    struct xdp_desc *tx_descs;
    uint32_t *fr_prod;
    uint32_t *fr_cons;
    uint32_t *fr_flags;
    uint64_t *fr_descs;
    uint32_t *cr_prod;
    uint32_t *cr_cons;
    uint64_t *cr_descs;
    uint32_t cached_fr_prod;
    uint32_t cached_tx_prod;
    uint32_t tx_slot;
    int xdp_prog_fd;
    int xsks_map_fd;
    uint32_t xdp_attach_flags;
#endif
} LinuxChannelState;

static LinuxChannelState g_channels[2];
static EthercatTrafficGuard g_traffic;
static uint64_t g_sent;
static uint64_t g_received;
static int g_failure;
static char g_last_error[256];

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
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static void spin_backoff_ns(uint64_t delay_ns) {
    uint64_t target = monotonic_ns() + delay_ns;
    while (monotonic_ns() < target) {
        cpu_relax_pause();
    }
}

static void attach_ethercat_bpf(int fd) {
    struct sock_filter code[4] = {
        {0x28, 0, 0, 0x0000000c},
        {0x15, 0, 1, 0x000088a4},
        {0x06, 0, 0, 0x0000ffff},
        {0x06, 0, 0, 0x00000000},
    };
    struct sock_fprog bpf = {
        .len = 4,
        .filter = code,
    };
    (void)setsockopt(fd, SOL_SOCKET, SO_ATTACH_FILTER, &bpf, sizeof(bpf));
#ifdef SO_BUSY_POLL
    int busy_us = 50;
    (void)setsockopt(fd, SOL_SOCKET, SO_BUSY_POLL, &busy_us, sizeof(busy_us));
#endif
}

#ifdef HAVE_AF_XDP
static int sys_bpf(enum bpf_cmd cmd, union bpf_attr *attr, unsigned int size) {
    return (int)syscall(__NR_bpf, cmd, attr, size);
}

static int nic_is_single_rx_queue(const char *ifname) {
    char path[256];
    snprintf(path, sizeof(path), "/sys/class/net/%s/queues/rx-1", ifname);
    return access(path, F_OK) != 0;
}

static int netlink_set_xdp_fd(int ifindex, int prog_fd, uint32_t flags) {
    int nl = socket(AF_NETLINK, SOCK_RAW | SOCK_CLOEXEC, NETLINK_ROUTE);
    if (nl < 0)
        return -1;

    struct {
        struct nlmsghdr nh;
        struct ifinfomsg ifinfo;
        char attrbuf[64];
    } req;

    memset(&req, 0, sizeof(req));
    req.nh.nlmsg_len = NLMSG_LENGTH(sizeof(struct ifinfomsg));
    req.nh.nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK;
    req.nh.nlmsg_type = RTM_NEWLINK;
    req.nh.nlmsg_seq = 1;
    req.ifinfo.ifi_family = AF_UNSPEC;
    req.ifinfo.ifi_index = ifindex;

    struct rtattr *nest = (struct rtattr *)(((char *)&req) + NLMSG_ALIGN(req.nh.nlmsg_len));
    nest->rta_type = IFLA_XDP;
    nest->rta_len = RTA_LENGTH(0);
    req.nh.nlmsg_len = NLMSG_ALIGN(req.nh.nlmsg_len) + nest->rta_len;

    struct rtattr *rta_fd = (struct rtattr *)(((char *)&req) + NLMSG_ALIGN(req.nh.nlmsg_len));
    rta_fd->rta_type = IFLA_XDP_FD;
    rta_fd->rta_len = RTA_LENGTH(sizeof(int32_t));
    int32_t fd32 = (int32_t)prog_fd;
    memcpy(RTA_DATA(rta_fd), &fd32, sizeof(fd32));
    req.nh.nlmsg_len = NLMSG_ALIGN(req.nh.nlmsg_len) + RTA_ALIGN(rta_fd->rta_len);
    nest->rta_len = (unsigned short)((char *)&req + req.nh.nlmsg_len - (char *)nest);

    if (flags != 0) {
        struct rtattr *rta_fl = (struct rtattr *)(((char *)&req) + NLMSG_ALIGN(req.nh.nlmsg_len));
        rta_fl->rta_type = IFLA_XDP_FLAGS;
        rta_fl->rta_len = RTA_LENGTH(sizeof(uint32_t));
        memcpy(RTA_DATA(rta_fl), &flags, sizeof(flags));
        req.nh.nlmsg_len = NLMSG_ALIGN(req.nh.nlmsg_len) + RTA_ALIGN(rta_fl->rta_len);
        nest->rta_len = (unsigned short)((char *)&req + req.nh.nlmsg_len - (char *)nest);
    }

    int rc = -1;
    if (send(nl, &req, req.nh.nlmsg_len, 0) >= 0) {
        char resp[512];
        ssize_t n = recv(nl, resp, sizeof(resp), 0);
        if (n >= (ssize_t)sizeof(struct nlmsghdr)) {
            struct nlmsghdr *rnh = (struct nlmsghdr *)resp;
            if (rnh->nlmsg_type == NLMSG_ERROR &&
                n >= (ssize_t)NLMSG_SPACE(sizeof(struct nlmsgerr))) {
                struct nlmsgerr *err = (struct nlmsgerr *)NLMSG_DATA(rnh);
                if (err->error == 0)
                    rc = 0;
            }
        }
    }
    close(nl);
    return rc;
}

static void cleanup_af_xdp(LinuxChannelState *ch, int *psock) {
    if (ch->xdp_prog_fd >= 0 && ch->ifindex > 0) {
        (void)netlink_set_xdp_fd(ch->ifindex, -1, ch->xdp_attach_flags);
    }
    if (*psock >= 0) {
        close(*psock);
        *psock = -1;
    }
    if (ch->rx_map && ch->rx_map != MAP_FAILED)
        munmap(ch->rx_map, ch->rx_map_size);
    if (ch->tx_map && ch->tx_map != MAP_FAILED)
        munmap(ch->tx_map, ch->tx_map_size);
    if (ch->fr_map && ch->fr_map != MAP_FAILED)
        munmap(ch->fr_map, ch->fr_map_size);
    if (ch->cr_map && ch->cr_map != MAP_FAILED)
        munmap(ch->cr_map, ch->cr_map_size);
    if (ch->umem_area)
        free(ch->umem_area);
    if (ch->xdp_prog_fd >= 0)
        close(ch->xdp_prog_fd);
    if (ch->xsks_map_fd >= 0)
        close(ch->xsks_map_fd);
    ch->rx_map = NULL;
    ch->tx_map = NULL;
    ch->fr_map = NULL;
    ch->cr_map = NULL;
    ch->umem_area = NULL;
    ch->xdp_prog_fd = -1;
    ch->xsks_map_fd = -1;
}

static int try_setup_af_xdp(LinuxChannelState *ch, const char *ifname, int ifindex, int *psock) {
    const char *pref = getenv("RTLINK_ETHERCAT_BACKEND");
    if (pref && (strcmp(pref, "packet_mmap") == 0 || strcmp(pref, "raw") == 0))
        return 0;
    int force_xdp = pref && strcmp(pref, "af_xdp") == 0;
    if (!force_xdp && !nic_is_single_rx_queue(ifname))
        return 0;

    ch->xdp_prog_fd = -1;
    ch->xsks_map_fd = -1;
    ch->ifindex = ifindex;

    int xsk = socket(AF_XDP, SOCK_RAW | SOCK_CLOEXEC, 0);
    if (xsk < 0)
        return 0;
    *psock = xsk;

    ch->umem_size = (size_t)XSK_NUM_FRAMES * (size_t)XSK_FRAME_SIZE;
    void *umem_ptr = NULL;
    if (posix_memalign(&umem_ptr, (size_t)sysconf(_SC_PAGESIZE), ch->umem_size) != 0 || !umem_ptr) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }
    memset(umem_ptr, 0, ch->umem_size);
    ch->umem_area = (uint8_t *)umem_ptr;

    struct xdp_umem_reg mr;
    memset(&mr, 0, sizeof(mr));
    mr.addr = (uint64_t)(uintptr_t)ch->umem_area;
    mr.len = ch->umem_size;
    mr.chunk_size = XSK_FRAME_SIZE;
    mr.headroom = 0;
    uint32_t ring_sz = XSK_RING_SIZE;
    if (setsockopt(xsk, SOL_XDP, XDP_UMEM_REG, &mr, sizeof(mr)) < 0 ||
        setsockopt(xsk, SOL_XDP, XDP_UMEM_FILL_RING, &ring_sz, sizeof(ring_sz)) < 0 ||
        setsockopt(xsk, SOL_XDP, XDP_UMEM_COMPLETION_RING, &ring_sz, sizeof(ring_sz)) < 0 ||
        setsockopt(xsk, SOL_XDP, XDP_RX_RING, &ring_sz, sizeof(ring_sz)) < 0 ||
        setsockopt(xsk, SOL_XDP, XDP_TX_RING, &ring_sz, sizeof(ring_sz)) < 0) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

    struct xdp_mmap_offsets off;
    socklen_t optlen = sizeof(off);
    if (getsockopt(xsk, SOL_XDP, XDP_MMAP_OFFSETS, &off, &optlen) < 0) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

    ch->fr_map_size = off.fr.desc + XSK_RING_SIZE * sizeof(uint64_t);
    ch->cr_map_size = off.cr.desc + XSK_RING_SIZE * sizeof(uint64_t);
    ch->rx_map_size = off.rx.desc + XSK_RING_SIZE * sizeof(struct xdp_desc);
    ch->tx_map_size = off.tx.desc + XSK_RING_SIZE * sizeof(struct xdp_desc);

    ch->fr_map = mmap(NULL,
                      ch->fr_map_size,
                      PROT_READ | PROT_WRITE,
                      MAP_SHARED | MAP_POPULATE,
                      xsk,
                      XDP_UMEM_PGOFF_FILL_RING);
    ch->cr_map = mmap(NULL,
                      ch->cr_map_size,
                      PROT_READ | PROT_WRITE,
                      MAP_SHARED | MAP_POPULATE,
                      xsk,
                      XDP_UMEM_PGOFF_COMPLETION_RING);
    ch->rx_map = mmap(NULL,
                      ch->rx_map_size,
                      PROT_READ | PROT_WRITE,
                      MAP_SHARED | MAP_POPULATE,
                      xsk,
                      XDP_PGOFF_RX_RING);
    ch->tx_map = mmap(NULL,
                      ch->tx_map_size,
                      PROT_READ | PROT_WRITE,
                      MAP_SHARED | MAP_POPULATE,
                      xsk,
                      XDP_PGOFF_TX_RING);

    if (ch->fr_map == MAP_FAILED || ch->cr_map == MAP_FAILED || ch->rx_map == MAP_FAILED ||
        ch->tx_map == MAP_FAILED) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

    ch->fr_prod = (uint32_t *)(ch->fr_map + off.fr.producer);
    ch->fr_cons = (uint32_t *)(ch->fr_map + off.fr.consumer);
    ch->fr_flags = (uint32_t *)(ch->fr_map + off.fr.flags);
    ch->fr_descs = (uint64_t *)(ch->fr_map + off.fr.desc);
    ch->cr_prod = (uint32_t *)(ch->cr_map + off.cr.producer);
    ch->cr_cons = (uint32_t *)(ch->cr_map + off.cr.consumer);
    ch->cr_descs = (uint64_t *)(ch->cr_map + off.cr.desc);
    ch->rx_prod = (uint32_t *)(ch->rx_map + off.rx.producer);
    ch->rx_cons = (uint32_t *)(ch->rx_map + off.rx.consumer);
    ch->rx_descs = (struct xdp_desc *)(ch->rx_map + off.rx.desc);
    ch->tx_prod = (uint32_t *)(ch->tx_map + off.tx.producer);
    ch->tx_cons = (uint32_t *)(ch->tx_map + off.tx.consumer);
    ch->tx_flags = (uint32_t *)(ch->tx_map + off.tx.flags);
    ch->tx_descs = (struct xdp_desc *)(ch->tx_map + off.tx.desc);

    for (uint32_t i = 0; i < XSK_RING_SIZE; i++) {
        ch->fr_descs[i] = (uint64_t)i * XSK_FRAME_SIZE;
    }
    __atomic_store_n(ch->fr_prod, XSK_RING_SIZE, __ATOMIC_RELEASE);
    ch->cached_fr_prod = XSK_RING_SIZE;
    ch->cached_tx_prod = 0;
    ch->tx_slot = 0;

    union bpf_attr map_attr;
    memset(&map_attr, 0, sizeof(map_attr));
    map_attr.map_type = BPF_MAP_TYPE_XSKMAP;
    map_attr.key_size = sizeof(uint32_t);
    map_attr.value_size = sizeof(uint32_t);
    map_attr.max_entries = 64;
    ch->xsks_map_fd = sys_bpf(BPF_MAP_CREATE, &map_attr, sizeof(map_attr));
    if (ch->xsks_map_fd < 0) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

    uint16_t etype_be = htons(ETH_P_ECAT);
    struct bpf_insn insns[15] = {
        {.code = BPF_LDX | BPF_MEM | BPF_W, .dst_reg = BPF_REG_2, .src_reg = BPF_REG_1, .off = 0},
        {.code = BPF_LDX | BPF_MEM | BPF_W, .dst_reg = BPF_REG_3, .src_reg = BPF_REG_1, .off = 4},
        {.code = BPF_ALU64 | BPF_MOV | BPF_X, .dst_reg = BPF_REG_4, .src_reg = BPF_REG_2},
        {.code = BPF_ALU64 | BPF_ADD | BPF_K, .dst_reg = BPF_REG_4, .imm = 14},
        {.code = BPF_JMP | BPF_JGT | BPF_X, .dst_reg = BPF_REG_4, .src_reg = BPF_REG_3, .off = 8},
        {.code = BPF_LDX | BPF_MEM | BPF_H, .dst_reg = BPF_REG_5, .src_reg = BPF_REG_2, .off = 12},
        {.code = BPF_JMP | BPF_JNE | BPF_K,
         .dst_reg = BPF_REG_5,
         .off = 6,
         .imm = (int32_t)etype_be},
        {.code = BPF_LDX | BPF_MEM | BPF_W, .dst_reg = BPF_REG_2, .src_reg = BPF_REG_1, .off = 16},
        {.code = BPF_LD | BPF_DW | BPF_IMM,
         .dst_reg = BPF_REG_1,
         .src_reg = BPF_PSEUDO_MAP_FD,
         .imm = ch->xsks_map_fd},
        {.code = 0, .dst_reg = 0, .src_reg = 0, .off = 0, .imm = 0},
        {.code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = BPF_REG_3, .imm = XDP_PASS},
        {.code = BPF_JMP | BPF_CALL, .imm = BPF_FUNC_redirect_map},
        {.code = BPF_JMP | BPF_EXIT},
        {.code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = BPF_REG_0, .imm = XDP_PASS},
        {.code = BPF_JMP | BPF_EXIT},
    };

    static const char license_str[] = "GPL";
    union bpf_attr prog_attr;
    memset(&prog_attr, 0, sizeof(prog_attr));
    prog_attr.prog_type = BPF_PROG_TYPE_XDP;
    prog_attr.insn_cnt = 15;
    prog_attr.insns = (uint64_t)(uintptr_t)insns;
    prog_attr.license = (uint64_t)(uintptr_t)license_str;
    ch->xdp_prog_fd = sys_bpf(BPF_PROG_LOAD, &prog_attr, sizeof(prog_attr));
    if (ch->xdp_prog_fd < 0) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

    uint32_t attach_modes[2] = {
        XDP_FLAGS_UPDATE_IF_NOEXIST | XDP_FLAGS_DRV_MODE,
        XDP_FLAGS_UPDATE_IF_NOEXIST | XDP_FLAGS_SKB_MODE,
    };
    int attached = 0;
    for (int m = 0; m < 2; m++) {
        if (netlink_set_xdp_fd(ifindex, ch->xdp_prog_fd, attach_modes[m]) == 0) {
            ch->xdp_attach_flags = attach_modes[m];
            attached = 1;
            break;
        }
    }
    if (!attached) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

    struct sockaddr_xdp sxdp;
    memset(&sxdp, 0, sizeof(sxdp));
    sxdp.sxdp_family = AF_XDP;
    sxdp.sxdp_ifindex = (uint32_t)ifindex;
    sxdp.sxdp_queue_id = 0;
    sxdp.sxdp_flags = XDP_USE_NEED_WAKEUP;
    if (bind(xsk, (struct sockaddr *)&sxdp, sizeof(sxdp)) < 0) {
        sxdp.sxdp_flags = XDP_COPY | XDP_USE_NEED_WAKEUP;
        if (bind(xsk, (struct sockaddr *)&sxdp, sizeof(sxdp)) < 0) {
            cleanup_af_xdp(ch, psock);
            return 0;
        }
    }

    uint32_t qid = 0;
    uint32_t sock_val = (uint32_t)xsk;
    union bpf_attr upd_attr;
    memset(&upd_attr, 0, sizeof(upd_attr));
    upd_attr.map_fd = (uint32_t)ch->xsks_map_fd;
    upd_attr.key = (uint64_t)(uintptr_t)&qid;
    upd_attr.value = (uint64_t)(uintptr_t)&sock_val;
    upd_attr.flags = BPF_ANY;
    if (sys_bpf(BPF_MAP_UPDATE_ELEM, &upd_attr, sizeof(upd_attr)) < 0) {
        cleanup_af_xdp(ch, psock);
        return 0;
    }

#ifdef SO_PREFER_BUSY_POLL
    int one = 1;
    (void)setsockopt(xsk, SOL_SOCKET, SO_PREFER_BUSY_POLL, &one, sizeof(one));
#endif
#ifdef SO_BUSY_POLL
    int busy_us = 50;
    (void)setsockopt(xsk, SOL_SOCKET, SO_BUSY_POLL, &busy_us, sizeof(busy_us));
#endif
    ch->mode = LINUX_BACKEND_AF_XDP;
    return 1;
}
#endif

static int try_setup_packet_mmap(LinuxChannelState *ch, int fd) {
    const char *pref = getenv("RTLINK_ETHERCAT_BACKEND");
    if (pref && strcmp(pref, "raw") == 0)
        return 0;
    int ver = TPACKET_V2;
    if (setsockopt(fd, SOL_PACKET, PACKET_VERSION, &ver, sizeof(ver)) < 0)
        return 0;
    struct tpacket_req req;
    memset(&req, 0, sizeof(req));
    req.tp_block_size = MMAP_BLOCK_SIZE;
    req.tp_block_nr = MMAP_BLOCK_NR;
    req.tp_frame_size = MMAP_FRAME_SIZE;
    req.tp_frame_nr = MMAP_FRAME_NR;
    if (setsockopt(fd, SOL_PACKET, PACKET_RX_RING, &req, sizeof(req)) < 0)
        return 0;
    if (setsockopt(fd, SOL_PACKET, PACKET_TX_RING, &req, sizeof(req)) < 0)
        return 0;
#ifdef PACKET_LOSS
    int loss = 1;
    (void)setsockopt(fd, SOL_PACKET, PACKET_LOSS, &loss, sizeof(loss));
#endif
    ch->rx_ring_bytes = (size_t)MMAP_BLOCK_SIZE * (size_t)MMAP_BLOCK_NR;
    ch->mmap_total = ch->rx_ring_bytes * 2u;
    void *mapped =
        mmap(NULL, ch->mmap_total, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_LOCKED, fd, 0);
    if (mapped == MAP_FAILED) {
        mapped = mmap(NULL, ch->mmap_total, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    }
    if (mapped == MAP_FAILED)
        return 0;
    ch->mmap_base = (uint8_t *)mapped;
    ch->rx_cursor = 0;
    ch->tx_cursor = 0;
    ch->mode = LINUX_BACKEND_PACKET_MMAP;
    return 1;
}

static void ecx_clear_rxbufstat(int *rxbufstat) {
    for (int i = 0; i < EC_MAXBUF; i++) {
        rxbufstat[i] = EC_BUF_EMPTY;
    }
}

int ecx_setupnic(ecx_portt *port, const char *ifname, int secondary) {
    int *psock;
    int slot = secondary ? 1 : 0;
    pthread_mutexattr_t mutexattr;

    if (secondary) {
        if (!port->redport)
            return 0;
        psock = &(port->redport->sockhandle);
        *psock = -1;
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
        pthread_mutexattr_init(&mutexattr);
        pthread_mutexattr_setprotocol(&mutexattr, PTHREAD_PRIO_INHERIT);
        pthread_mutex_init(&(port->getindex_mutex), &mutexattr);
        pthread_mutex_init(&(port->tx_mutex), &mutexattr);
        pthread_mutex_init(&(port->rx_mutex), &mutexattr);
        pthread_mutexattr_destroy(&mutexattr);
        port->sockhandle = -1;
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

    memset(&g_channels[slot], 0, sizeof(g_channels[slot]));
#ifdef HAVE_AF_XDP
    g_channels[slot].xdp_prog_fd = -1;
    g_channels[slot].xsks_map_fd = -1;
#endif

    int ctrl = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (ctrl < 0)
        ctrl = socket(PF_PACKET, SOCK_RAW | SOCK_CLOEXEC, htons(ETH_P_ECAT));
    if (ctrl < 0) {
        snprintf(g_last_error, sizeof(g_last_error), "socket failed: errno=%d", errno);
        return 0;
    }
    struct ifreq ifr;
    memset(&ifr, 0, sizeof(ifr));
    snprintf(ifr.ifr_name, sizeof(ifr.ifr_name), "%s", ifname);
    if (ioctl(ctrl, SIOCGIFINDEX, &ifr) < 0) {
        snprintf(g_last_error, sizeof(g_last_error), "SIOCGIFINDEX(%s) errno=%d", ifname, errno);
        close(ctrl);
        return 0;
    }
    int ifindex = ifr.ifr_ifindex;
    memset(&ifr, 0, sizeof(ifr));
    snprintf(ifr.ifr_name, sizeof(ifr.ifr_name), "%s", ifname);
    if (ioctl(ctrl, SIOCGIFFLAGS, &ifr) == 0) {
        ifr.ifr_flags = (short)(ifr.ifr_flags | IFF_PROMISC | IFF_BROADCAST | IFF_UP);
        (void)ioctl(ctrl, SIOCSIFFLAGS, &ifr);
    }
    close(ctrl);

    int ready = 0;
#ifdef HAVE_AF_XDP
    if (try_setup_af_xdp(&g_channels[slot], ifname, ifindex, psock)) {
        ready = 1;
    }
#endif
    if (!ready) {
        int fd = socket(PF_PACKET, SOCK_RAW | SOCK_CLOEXEC, htons(ETH_P_ECAT));
        if (fd < 0) {
            snprintf(g_last_error, sizeof(g_last_error), "PF_PACKET socket errno=%d", errno);
            return 0;
        }
        int flags = fcntl(fd, F_GETFL, 0);
        if (flags >= 0)
            (void)fcntl(fd, F_SETFL, flags | O_NONBLOCK);
        int dontroute = 1;
        (void)setsockopt(fd, SOL_SOCKET, SO_DONTROUTE, &dontroute, sizeof(dontroute));
        int buf_sz = 262144;
        (void)setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &buf_sz, sizeof(buf_sz));
        (void)setsockopt(fd, SOL_SOCKET, SO_SNDBUF, &buf_sz, sizeof(buf_sz));
        attach_ethercat_bpf(fd);

        g_channels[slot].ifindex = ifindex;
        (void)try_setup_packet_mmap(&g_channels[slot], fd);

        struct sockaddr_ll sll;
        memset(&sll, 0, sizeof(sll));
        sll.sll_family = AF_PACKET;
        sll.sll_ifindex = ifindex;
        sll.sll_protocol = htons(ETH_P_ECAT);
        if (bind(fd, (struct sockaddr *)&sll, sizeof(sll)) < 0) {
            snprintf(g_last_error, sizeof(g_last_error), "bind(%s) errno=%d", ifname, errno);
            if (g_channels[slot].mmap_base) {
                munmap(g_channels[slot].mmap_base, g_channels[slot].mmap_total);
                g_channels[slot].mmap_base = NULL;
            }
            close(fd);
            return 0;
        }
        *psock = fd;
    }

    for (int i = 0; i < EC_MAXBUF; i++) {
        ec_setupheader(&(port->txbuf[i]));
        port->rxbufstat[i] = EC_BUF_EMPTY;
    }
    ec_setupheader(&(port->txbuf2));
    return 1;
}

static void close_linux_slot(int slot, int *psock) {
    LinuxChannelState *ch = &g_channels[slot];
#ifdef HAVE_AF_XDP
    if (ch->mode == LINUX_BACKEND_AF_XDP) {
        cleanup_af_xdp(ch, psock);
        ch->mode = LINUX_BACKEND_RAW;
        return;
    }
#endif
    if (ch->mmap_base) {
        munmap(ch->mmap_base, ch->mmap_total);
        ch->mmap_base = NULL;
    }
    if (*psock >= 0) {
        close(*psock);
        *psock = -1;
    }
    ch->mode = LINUX_BACKEND_RAW;
}

int ecx_closenic(ecx_portt *port) {
    close_linux_slot(0, &(port->sockhandle));
    if (port->redport) {
        close_linux_slot(1, &(port->redport->sockhandle));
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

static int transmit_raw_bytes(int slot, int fd, const uint8_t *data, int length) {
    if (g_traffic.conflict || fd < 0 || !data || length <= 0 || length > 1518)
        return -1;
    ethercat_traffic_record_sent(&g_traffic, data, (size_t)length);
    LinuxChannelState *ch = &g_channels[slot];

#ifdef HAVE_AF_XDP
    if (ch->mode == LINUX_BACKEND_AF_XDP) {
        uint32_t cr_p = __atomic_load_n(ch->cr_prod, __ATOMIC_ACQUIRE);
        uint32_t cr_c = *ch->cr_cons;
        if (cr_p != cr_c) {
            __atomic_store_n(ch->cr_cons, cr_p, __ATOMIC_RELEASE);
        }
        uint32_t tx_c = __atomic_load_n(ch->tx_cons, __ATOMIC_ACQUIRE);
        if (ch->cached_tx_prod - tx_c >= XSK_RING_SIZE)
            return -1;
        uint32_t frame_idx = XSK_TX_BASE + (ch->tx_slot & (XSK_RING_SIZE - 1u));
        ch->tx_slot++;
        uint64_t addr = (uint64_t)frame_idx * XSK_FRAME_SIZE;
        memcpy(ch->umem_area + addr, data, (size_t)length);
        uint32_t ring_idx = ch->cached_tx_prod & (XSK_RING_SIZE - 1u);
        ch->tx_descs[ring_idx].addr = addr;
        ch->tx_descs[ring_idx].len = (uint32_t)length;
        ch->tx_descs[ring_idx].options = 0;
        ch->cached_tx_prod++;
        __atomic_store_n(ch->tx_prod, ch->cached_tx_prod, __ATOMIC_RELEASE);
        if (__atomic_load_n(ch->tx_flags, __ATOMIC_ACQUIRE) & XDP_RING_NEED_WAKEUP) {
            if (sendto(fd, NULL, 0, MSG_DONTWAIT, NULL, 0) < 0 && errno != EBUSY &&
                errno != EAGAIN && errno != ENOBUFS) {
                g_failure = 2;
                snprintf(g_last_error, sizeof(g_last_error), "AF_XDP sendto errno=%d", errno);
                return -1;
            }
        }
        g_sent++;
        return length;
    }
#endif

    if (ch->mode == LINUX_BACKEND_PACKET_MMAP && ch->mmap_base) {
        uint8_t *tx_base = ch->mmap_base + ch->rx_ring_bytes;
        struct tpacket2_hdr *hdr =
            (struct tpacket2_hdr *)(tx_base + ch->tx_cursor * MMAP_FRAME_SIZE);
        uint32_t status = __atomic_load_n(&hdr->tp_status, __ATOMIC_ACQUIRE);
        if ((status & (TP_STATUS_SEND_REQUEST | TP_STATUS_SENDING)) == 0) {
            uint8_t *payload = (uint8_t *)hdr + TPACKET_ALIGN(sizeof(struct tpacket2_hdr));
            memcpy(payload, data, (size_t)length);
            hdr->tp_len = (uint32_t)length;
            hdr->tp_snaplen = (uint32_t)length;
            __atomic_store_n(&hdr->tp_status, TP_STATUS_SEND_REQUEST, __ATOMIC_RELEASE);
            ch->tx_cursor = (ch->tx_cursor + 1u) & (MMAP_FRAME_NR - 1u);
            ssize_t r = sendto(fd, NULL, 0, MSG_DONTWAIT, NULL, 0);
            if (r < 0 && errno != EAGAIN && errno != EWOULDBLOCK) {
                g_failure = 2;
                snprintf(g_last_error, sizeof(g_last_error), "PACKET_MMAP sendto errno=%d", errno);
                return -1;
            }
            g_sent++;
            return length;
        }
    }

    ssize_t rval = send(fd, data, (size_t)length, MSG_DONTWAIT);
    if (rval < 0) {
        g_failure = 2;
        snprintf(g_last_error, sizeof(g_last_error), "send errno=%d", errno);
        return -1;
    }
    g_sent++;
    return (int)rval;
}

int ecx_outframe(ecx_portt *port, int idx, int stacknumber) {
    ec_stackT *stack = !stacknumber ? &(port->stack) : &(port->redport->stack);
    int lp = (*stack->txbuflength)[idx];
    (*stack->rxbufstat)[idx] = EC_BUF_TX;
    int rval = transmit_raw_bytes(stacknumber ? 1 : 0, *stack->sock, (*stack->txbuf)[idx], lp);
    if (rval < 0) {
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
        if (transmit_raw_bytes(1,
                               port->redport->sockhandle,
                               (const uint8_t *)&(port->txbuf2),
                               port->txbuflength2) < 0) {
            port->redport->rxbufstat[idx] = EC_BUF_EMPTY;
        }
        pthread_mutex_unlock(&(port->tx_mutex));
    }
    return rval;
}

static int ingest_received_frame(ec_stackT *stack, int idx, const uint8_t *pkt, size_t len) {
    if (len < ETH_HEADERSIZE + 2)
        return EC_NOFRAME;
    g_received++;
    if (ethercat_traffic_record_received(&g_traffic, pkt, len))
        return EC_NOFRAME;

    const ec_etherheadert *ehp = (const ec_etherheadert *)pkt;
    if (ehp->etype != htons(ETH_P_ECAT))
        return EC_OTHERFRAME;

    const ec_comt *ecp = (const ec_comt *)(pkt + ETH_HEADERSIZE);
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
        memcpy(rxbuf, pkt + ETH_HEADERSIZE, want);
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
        memcpy(rxbuf, pkt + ETH_HEADERSIZE, want);
        (*stack->rxbufstat)[idxf] = EC_BUF_RCVD;
        (*stack->rxsa)[idxf] = ntohs(ehp->sa1);
    }
    return EC_OTHERFRAME;
}

static int poll_next_frame(ecx_portt *port, ec_stackT *stack, int slot, int idx) {
    int fd = *stack->sock;
    if (fd < 0 || g_failure)
        return EC_NOFRAME;
    LinuxChannelState *ch = &g_channels[slot];

#ifdef HAVE_AF_XDP
    if (ch->mode == LINUX_BACKEND_AF_XDP) {
        uint32_t rx_p = __atomic_load_n(ch->rx_prod, __ATOMIC_ACQUIRE);
        uint32_t rx_c = *ch->rx_cons;
        if (rx_p == rx_c) {
            if (__atomic_load_n(ch->fr_flags, __ATOMIC_ACQUIRE) & XDP_RING_NEED_WAKEUP) {
                struct pollfd pfd = {.fd = fd, .events = POLLIN, .revents = 0};
                (void)poll(&pfd, 1, 0);
            }
            rx_p = __atomic_load_n(ch->rx_prod, __ATOMIC_ACQUIRE);
            if (rx_p == rx_c)
                return EC_NOFRAME;
        }
        uint32_t ring_idx = rx_c & (XSK_RING_SIZE - 1u);
        uint64_t addr = ch->rx_descs[ring_idx].addr;
        uint32_t len = ch->rx_descs[ring_idx].len;
        const uint8_t *pkt = ch->umem_area + addr;
        int rval = ingest_received_frame(stack, idx, pkt, (size_t)len);
        __atomic_store_n(ch->rx_cons, rx_c + 1u, __ATOMIC_RELEASE);

        uint32_t fr_idx = ch->cached_fr_prod & (XSK_RING_SIZE - 1u);
        ch->fr_descs[fr_idx] = addr & ~(uint64_t)(XSK_FRAME_SIZE - 1u);
        ch->cached_fr_prod++;
        __atomic_store_n(ch->fr_prod, ch->cached_fr_prod, __ATOMIC_RELEASE);
        return rval;
    }
#endif

    if (ch->mode == LINUX_BACKEND_PACKET_MMAP && ch->mmap_base) {
        struct tpacket2_hdr *hdr =
            (struct tpacket2_hdr *)(ch->mmap_base + ch->rx_cursor * MMAP_FRAME_SIZE);
        uint32_t status = __atomic_load_n(&hdr->tp_status, __ATOMIC_ACQUIRE);
        if ((status & TP_STATUS_USER) == 0)
            return EC_NOFRAME;
        const uint8_t *pkt = (const uint8_t *)hdr + hdr->tp_mac;
        size_t len = hdr->tp_snaplen;
        int rval = ingest_received_frame(stack, idx, pkt, len);
        __atomic_store_n(&hdr->tp_status, TP_STATUS_KERNEL, __ATOMIC_RELEASE);
        ch->rx_cursor = (ch->rx_cursor + 1u) & (MMAP_FRAME_NR - 1u);
        return rval;
    }

    ssize_t bytesrx = recv(fd, (*stack->tempbuf), sizeof(port->tempinbuf), MSG_DONTWAIT);
    if (bytesrx <= 0) {
        if (bytesrx < 0 && errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR) {
            g_failure = 1;
            snprintf(g_last_error, sizeof(g_last_error), "recv errno=%d", errno);
        }
        port->tempinbufs = 0;
        return EC_NOFRAME;
    }
    port->tempinbufs = (int)bytesrx;
    return ingest_received_frame(stack, idx, (const uint8_t *)(*stack->tempbuf), (size_t)bytesrx);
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
        return poll_next_frame(port, stack, 0, idx);
    }
    pthread_mutex_lock(&(port->rx_mutex));
    int rval = poll_next_frame(port, stack, stacknumber ? 1 : 0, idx);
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
        if ((wkc <= EC_NOFRAME || wkc2 <= EC_NOFRAME) && wkc != EC_OTHERFRAME &&
            wkc2 != EC_OTHERFRAME && !g_traffic.conflict) {
            empty_polls++;
            if (g_channels[0].mode == LINUX_BACKEND_PACKET_MMAP) {
                cpu_relax_pause();
            } else {
                spin_backoff_ns(empty_polls < 16 ? 1200ull : 2500ull);
            }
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
                    cpu_relax_pause();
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
    switch (g_channels[0].mode) {
    case LINUX_BACKEND_AF_XDP:
        return "AF_XDP (eBPF XDP zero-copy)";
    case LINUX_BACKEND_PACKET_MMAP:
        return "PACKET_MMAP (TPACKET_V2 + BPF)";
    default:
        return "SOCK_RAW (BPF + busy-poll)";
    }
}

void ethercat_capture_details_primary(char *data, int capacity) {
    if (!data || capacity <= 0)
        return;
    snprintf(data,
             (size_t)capacity,
             "%s sent=%llu received=%llu; %s",
             ethercat_backend_label(),
             (unsigned long long)g_sent,
             (unsigned long long)g_received,
             g_last_error);
}

int ethercat_capture_check_primary(unsigned listen_ms, char *detail, int capacity) {
    uint64_t deadline = monotonic_ns() + (uint64_t)listen_ms * 1000000ull;
    for (unsigned n = 0; !g_traffic.conflict && !g_failure; ++n) {
        int r = poll_next_frame(&ecx_port, &(ecx_port.stack), 0, EC_MAXBUF);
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
