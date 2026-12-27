#include <winsock2.h>
#include <stdio.h>
#include <stdint.h>
#define HAVE_REMOTE
#include <pcap.h>
#include <Win32-Extensions.h>
#include "capture_guard.h"
#include "ethercat.h"
#include "traffic_guard.h"

static INIT_ONCE once = INIT_ONCE_STATIC_INIT;
static HMODULE module;
static pcap_t *(*open_fn)(const char *, int, int, int, struct pcap_rmtauth *, char *);
static int (*next_fn)(pcap_t *, struct pcap_pkthdr **, const u_char **);
static int (*send_fn)(pcap_t *, const u_char *, int);
static void (*close_fn)(pcap_t *);
static int (*find_fn)(pcap_if_t **, char *);
static void (*free_fn)(pcap_if_t *);
static int (*nonblock_fn)(pcap_t *, int, char *);
static int (*compile_fn)(pcap_t *, struct bpf_program *, const char *, int, bpf_u_int32);
static int (*filter_fn)(pcap_t *, struct bpf_program *);
static void (*freecode_fn)(struct bpf_program *);
static int (*stats_fn)(pcap_t *, struct pcap_stat *);
static char *(*error_fn)(pcap_t *);
static HANDLE (*event_fn)(pcap_t *);
static int (*min_to_copy_fn)(pcap_t *, int);
static int (*setbuff_fn)(pcap_t *, int);
static uint64_t sent, received;
static int failure;
static char last_error[PCAP_ERRBUF_SIZE];
static EthercatTrafficGuard traffic;

static BOOL CALLBACK load(PINIT_ONCE init, PVOID arg, PVOID *context) {
    wchar_t path[MAX_PATH];
    (void)init;
    (void)arg;
    (void)context;
    UINT size = GetSystemDirectoryW(path, MAX_PATH);
    if (!size || size + 18 >= MAX_PATH)
        return TRUE;
    wcscat_s(path, MAX_PATH, L"\\Npcap\\wpcap.dll");
    module =
        LoadLibraryExW(path, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!module)
        return TRUE;
#define LOAD(field, name)                                                                          \
    do {                                                                                           \
        FARPROC sym = GetProcAddress(module, name);                                                \
        memcpy(&field, &sym, sizeof(field));                                                       \
    } while (0)
    LOAD(open_fn, "pcap_open");
    LOAD(next_fn, "pcap_next_ex");
    LOAD(send_fn, "pcap_sendpacket");
    LOAD(close_fn, "pcap_close");
    LOAD(find_fn, "pcap_findalldevs");
    LOAD(free_fn, "pcap_freealldevs");
    LOAD(nonblock_fn, "pcap_setnonblock");
    LOAD(compile_fn, "pcap_compile");
    LOAD(filter_fn, "pcap_setfilter");
    LOAD(freecode_fn, "pcap_freecode");
    LOAD(stats_fn, "pcap_stats");
    LOAD(error_fn, "pcap_geterr");
    LOAD(event_fn, "pcap_getevent");
    LOAD(min_to_copy_fn, "pcap_setmintocopy");
    LOAD(setbuff_fn, "pcap_setbuff");
#undef LOAD
    return TRUE;
}

int ethercat_available(void) {
    InitOnceExecuteOnce(&once, load, NULL, NULL);
    return open_fn && next_fn && send_fn && close_fn && find_fn && free_fn && nonblock_fn &&
           compile_fn && filter_fn && freecode_fn && error_fn && event_fn;
}

pcap_t *pcap_open(const char *source,
                  int snaplen,
                  int flags,
                  int timeout,
                  struct pcap_rmtauth *auth,
                  char *error) {
    (void)timeout;
    char fallback_error[PCAP_ERRBUF_SIZE] = {0};
    char *err_out = error ? error : fallback_error;
    if (!ethercat_available()) {
        if (error)
            strcpy_s(error, PCAP_ERRBUF_SIZE, "Npcap is not installed");
        return NULL;
    }
    pcap_t *p = open_fn(source, snaplen, flags, 1, auth, err_out);
    if (!p)
        return NULL;
    if (setbuff_fn)
        (void)setbuff_fn(p, 262144);
    if (min_to_copy_fn && min_to_copy_fn(p, 0) != 0) {
        if (error)
            snprintf(error, PCAP_ERRBUF_SIZE, "%s", error_fn(p));
        close_fn(p);
        return NULL;
    }
    struct bpf_program filter;
    if (nonblock_fn(p, 1, err_out) != 0) {
        close_fn(p);
        return NULL;
    }
    if (compile_fn(p, &filter, "ether proto 0x88a4", 1, 0xffffffffu) != 0) {
        if (error)
            snprintf(error, PCAP_ERRBUF_SIZE, "%s", error_fn(p));
        close_fn(p);
        return NULL;
    }
    int ok = filter_fn(p, &filter);
    freecode_fn(&filter);
    if (ok != 0) {
        if (error)
            snprintf(error, PCAP_ERRBUF_SIZE, "%s", error_fn(p));
        close_fn(p);
        return NULL;
    }
    sent = received = 0;
    failure = 0;
    last_error[0] = 0;
    memset(&traffic, 0, sizeof(traffic));
    return p;
}

int pcap_next_ex(pcap_t *p, struct pcap_pkthdr **h, const u_char **d) {
    if (failure || !next_fn || !p)
        return -1;
    int result = next_fn(p, h, d);
    if (result > 0) {
        received++;
        if (h && *h && d && *d && ethercat_traffic_record_received(&traffic, *d, (*h)->caplen))
            return 0;
    } else if (result < 0) {
        failure = 1;
        snprintf(last_error, sizeof(last_error), "%s", error_fn(p));
    }
    return result;
}

int pcap_sendpacket(pcap_t *p, const u_char *data, int length) {
    if (traffic.conflict || !send_fn || !p || !data || length <= 0)
        return -1;
    ethercat_traffic_record_sent(&traffic, data, (size_t)length);
    int result = send_fn(p, data, length);
    if (result == 0)
        sent++;
    else {
        failure = 2;
        snprintf(last_error, sizeof(last_error), "%s", error_fn(p));
    }
    return result;
}

int ethercat_capture_failure(void) {
    return failure;
}

int ethercat_capture_conflict(void) {
    return traffic.conflict;
}

void ethercat_capture_details(pcap_t *p, char *data, int capacity);

int ethercat_capture_check(pcap_t *p, unsigned listen_ms, char *detail, int capacity) {
    ULONGLONG deadline = GetTickCount64() + listen_ms;
    for (unsigned n = 0; !traffic.conflict && !failure; ++n) {
        struct pcap_pkthdr *header = NULL;
        const u_char *data = NULL;
        int result = pcap_next_ex(p, &header, &data);
        if (!listen_ms && (result <= 0 || n >= 127))
            break;
        if (listen_ms && GetTickCount64() >= deadline)
            break;
        if (result == 0)
            Sleep(1);
    }
    if (traffic.conflict) {
        snprintf(detail,
                 capacity,
                 "External EtherCAT frame: source=%02X:%02X:%02X:%02X:%02X:%02X "
                 "command=0x%02X index=%u address=0x%04X register=0x%04X",
                 traffic.source[0],
                 traffic.source[1],
                 traffic.source[2],
                 traffic.source[3],
                 traffic.source[4],
                 traffic.source[5],
                 traffic.command,
                 traffic.index,
                 traffic.address,
                 traffic.reg);
        return -7;
    }
    if (failure) {
        ethercat_capture_details(p, detail, capacity);
        return -4;
    }
    return 1;
}

HANDLE pcap_getevent(pcap_t *p) {
    return event_fn(p);
}

void ethercat_capture_details(pcap_t *p, char *data, int capacity) {
    if (!data || capacity <= 0)
        return;
    struct pcap_stat stats = {0};
    if (stats_fn && stats_fn(p, &stats) == 0)
        snprintf(data,
                 capacity,
                 "Npcap sent=%llu received=%llu buffer_dropped=%u; %s",
                 (unsigned long long)sent,
                 (unsigned long long)received,
                 stats.ps_drop,
                 last_error);
    else
        snprintf(data,
                 capacity,
                 "Npcap sent=%llu received=%llu; %s",
                 (unsigned long long)sent,
                 (unsigned long long)received,
                 last_error);
}

const char *ethercat_backend_label(void) {
    return "Npcap (BPF JIT + QPC spin)";
}

int ethercat_capture_check_primary(unsigned listen_ms, char *detail, int capacity) {
    return ethercat_capture_check(ecx_port.sockhandle, listen_ms, detail, capacity);
}

void ethercat_capture_details_primary(char *data, int capacity) {
    ethercat_capture_details(ecx_port.sockhandle, data, capacity);
}

void pcap_close(pcap_t *p) {
    close_fn(p);
}

int pcap_findalldevs(pcap_if_t **list, char *error) {
    char fallback_error[PCAP_ERRBUF_SIZE] = {0};
    if (!ethercat_available()) {
        if (error)
            strcpy_s(error, PCAP_ERRBUF_SIZE, "Npcap is not installed");
        return -1;
    }
    return find_fn(list, error ? error : fallback_error);
}

void pcap_freealldevs(pcap_if_t *list) {
    free_fn(list);
}
