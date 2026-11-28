#include <assert.h>
#include "../../crates/rtlink/native/ethercat/npcap.c"

static int next_result, send_result, next_calls;

static int mock_next(pcap_t *p, struct pcap_pkthdr **h, const u_char **d) {
  (void)p;
  (void)h;
  (void)d;
  next_calls++;
  return next_result;
}

static int mock_send(pcap_t *p, const u_char *d, int size) {
  (void)p;
  (void)d;
  (void)size;
  return send_result;
}

static char *mock_error(pcap_t *p) {
  (void)p;
  return "test driver error";
}

static int mock_stats(pcap_t *p, struct pcap_stat *stats) {
  (void)p;
  stats->ps_drop = 7;
  return 0;
}

int main(void) {
  next_fn = mock_next;
  send_fn = mock_send;
  error_fn = mock_error;
  stats_fn = mock_stats;
  assert(pcap_sendpacket(NULL, NULL, 0) == 0);
  next_result = 1;
  assert(pcap_next_ex(NULL, NULL, NULL) == 1);
  next_result = 0;
  assert(pcap_next_ex(NULL, NULL, NULL) == 0);
  assert(!foc_ec_capture_failure());
  next_result = -1;
  assert(pcap_next_ex(NULL, NULL, NULL) == -1);
  assert(foc_ec_capture_failure() == 1);
  assert(pcap_next_ex(NULL, NULL, NULL) == -1 && next_calls == 3);
  char detail[512];
  foc_ec_capture_details(NULL, detail, sizeof(detail));
  assert(strstr(detail, "sent=1 received=1 buffer_dropped=7"));
  assert(strstr(detail, "test driver error"));
  send_result = -1;
  assert(pcap_sendpacket(NULL, NULL, 0) == -1);
  assert(foc_ec_capture_failure() == 2);
  stats_fn = NULL;
  foc_ec_capture_details(NULL, detail, sizeof(detail));
  assert(!strstr(detail, "buffer_dropped"));
  puts("PASS: capture counts, read/send errors, unavailable driver statistics");
  return 0;
}
