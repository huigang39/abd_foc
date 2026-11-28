#include <winsock2.h>
#include <stdio.h>
#include <stdint.h>
#define HAVE_REMOTE
#include <pcap.h>

static INIT_ONCE once = INIT_ONCE_STATIC_INIT;
static HMODULE module;
static pcap_t *(*open_fn)(const char *, int, int, int, struct pcap_rmtauth *,
                          char *);
static int (*next_fn)(pcap_t *, struct pcap_pkthdr **, const u_char **);
static int (*send_fn)(pcap_t *, const u_char *, int);
static void (*close_fn)(pcap_t *);
static int (*find_fn)(pcap_if_t **, char *);
static void (*free_fn)(pcap_if_t *);
static int (*nonblock_fn)(pcap_t *, int, char *);
static int (*compile_fn)(pcap_t *, struct bpf_program *, const char *, int,
                         bpf_u_int32);
static int (*filter_fn)(pcap_t *, struct bpf_program *);
static void (*freecode_fn)(struct bpf_program *);
static int (*stats_fn)(pcap_t *, struct pcap_stat *);
static char *(*error_fn)(pcap_t *);
static uint64_t sent, received;
static int failure;
static char last_error[PCAP_ERRBUF_SIZE];

static BOOL CALLBACK load(PINIT_ONCE init, PVOID arg, PVOID *context) {
  wchar_t path[MAX_PATH];
  (void)init;
  (void)arg;
  (void)context;
  UINT size = GetSystemDirectoryW(path, MAX_PATH);
  if (!size || size + 18 >= MAX_PATH)
    return TRUE;
  wcscat_s(path, MAX_PATH, L"\\Npcap\\wpcap.dll");
  module = LoadLibraryExW(path, NULL,
                          LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
                              LOAD_LIBRARY_SEARCH_SYSTEM32);
  if (!module)
    return TRUE;
#define LOAD(field, name) *(FARPROC *)&field = GetProcAddress(module, name)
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
#undef LOAD
  return TRUE;
}
int foc_ec_available(void) {
  InitOnceExecuteOnce(&once, load, NULL, NULL);
  return open_fn && next_fn && send_fn && close_fn && find_fn && free_fn &&
         nonblock_fn && compile_fn && filter_fn && freecode_fn && error_fn;
}
pcap_t *pcap_open(const char *source, int snaplen, int flags, int timeout,
                  struct pcap_rmtauth *auth, char *error) {
  (void)timeout;
  if (!foc_ec_available()) {
    strcpy_s(error, PCAP_ERRBUF_SIZE, "Npcap is not installed");
    return NULL;
  }
  pcap_t *p = open_fn(source, snaplen, flags, 1, auth, error);
  if (!p)
    return NULL;
  struct bpf_program filter;
  if (nonblock_fn(p, 1, error) != 0 ||
      compile_fn(p, &filter, "ether proto 0x88a4", 1, 0xffffffffu) != 0) {
    close_fn(p);
    return NULL;
  }
  int ok = filter_fn(p, &filter);
  freecode_fn(&filter);
  if (ok != 0) {
    close_fn(p);
    return NULL;
  }
  sent = received = 0;
  failure = 0;
  last_error[0] = 0;
  return p;
}
int pcap_next_ex(pcap_t *p, struct pcap_pkthdr **h, const u_char **d) {
  if (failure)
    return -1;
  int result = next_fn(p, h, d);
  if (result > 0)
    received++;
  else if (result < 0) {
    failure = 1;
    snprintf(last_error, sizeof(last_error), "%s", error_fn(p));
  }
  return result;
}
int pcap_sendpacket(pcap_t *p, const u_char *data, int length) {
  int result = send_fn(p, data, length);
  if (result == 0)
    sent++;
  else {
    failure = 2;
    snprintf(last_error, sizeof(last_error), "%s", error_fn(p));
  }
  return result;
}
int foc_ec_capture_failure(void) { return failure; }
void foc_ec_capture_details(pcap_t *p, char *data, int capacity) {
  if (!data || capacity <= 0)
    return;
  struct pcap_stat stats = {0};
  if (stats_fn && stats_fn(p, &stats) == 0)
    snprintf(data, capacity,
             "Npcap sent=%llu received=%llu buffer_dropped=%u; %s",
             (unsigned long long)sent, (unsigned long long)received,
             stats.ps_drop, last_error);
  else
    snprintf(data, capacity, "Npcap sent=%llu received=%llu; %s",
             (unsigned long long)sent, (unsigned long long)received,
             last_error);
}
void pcap_close(pcap_t *p) { close_fn(p); }
int pcap_findalldevs(pcap_if_t **list, char *error) {
  if (!foc_ec_available()) {
    strcpy_s(error, PCAP_ERRBUF_SIZE, "Npcap is not installed");
    return -1;
  }
  return find_fn(list, error);
}
void pcap_freealldevs(pcap_if_t *list) { free_fn(list); }
