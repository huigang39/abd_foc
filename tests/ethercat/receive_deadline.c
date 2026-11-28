#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <winsock2.h>
#include "ethercattype.h"
#include "nicdrv.h"

ecx_portt ecx_port;
static ecx_portt port;
static int scenario, reads, expired;
static struct pcap_pkthdr header;
static unsigned char packet[64];

pcap_t *pcap_open(const char *name, int snaplen, int flags, int timeout,
                  struct pcap_rmtauth *auth, char *error) {
  (void)name;
  (void)snaplen;
  (void)flags;
  (void)timeout;
  (void)auth;
  (void)error;
  return (pcap_t *)&port;
}

void pcap_close(pcap_t *p) { (void)p; }

int pcap_sendpacket(pcap_t *p, const u_char *data, int size) {
  (void)p;
  (void)data;
  (void)size;
  return 0;
}

int pcap_next_ex(pcap_t *p, struct pcap_pkthdr **h, const u_char **data) {
  (void)p;
  reads++;
  if (scenario == 0 || (!expired && scenario != 2))
    return 0;
  int index = 1;
  if (scenario == 3 && reads == 2)
    index = 2;
  if (scenario == 4)
    index = 2;
  memcpy(packet, port.txbuf[1], port.txbuflength[1]);
  packet[ETH_HEADERSIZE + 3] = (unsigned char)index;
  packet[port.txbuflength[1] - 2] = scenario == 5 ? 1 : 3;
  header.len = header.caplen = (unsigned)port.txbuflength[1];
  *h = &header;
  *data = packet;
  return 1;
}

void osal_timer_start(osal_timert *timer, uint32 timeout) {
  (void)timer;
  assert(timeout > 0);
}

boolean osal_timer_is_expired(osal_timert *timer) {
  (void)timer;
  expired = 1;
  return TRUE;
}

static int receive(int test) {
  scenario = test;
  reads = expired = 0;
  port.rxbufstat[1] = port.rxbufstat[2] = EC_BUF_TX;
  return ecx_waitinframe(&port, 1, 10000);
}

int main(void) {
  assert(ecx_setupnic(&port, "test", 0));
  port.txbuflength[1] = ETH_HEADERSIZE + EC_HEADERSIZE + 4 + EC_WKCSIZE;
  port.txbuflength[2] = port.txbuflength[1];
  ec_comt *frame = (ec_comt *)&port.txbuf[1][ETH_HEADERSIZE];
  frame->elength = htoes(0x1000 | (EC_HEADERSIZE + 4));
  frame->command = EC_CMD_LRW;
  frame->index = 1;
  frame->dlength = htoes(4);
  if (receive(1) != 3) {
    fputs("FAIL: queued response was discarded at the receive deadline\n", stderr);
    return 1;
  }
  assert(reads == 2 && expired);
  assert(receive(0) == EC_NOFRAME);
  assert(reads == 2);
  assert(receive(2) == 3);
  assert(reads == 1 && !expired);
  assert(receive(3) == 3);
  assert(reads == 3 && port.rxbufstat[2] == EC_BUF_RCVD);
  assert(receive(4) <= EC_NOFRAME);
  assert(reads == EC_MAXBUF + 1);
  assert(receive(5) == 1);
  assert(reads == 2);
  ecx_closenic(&port);
  puts("PASS: receive deadline, queued reply, ordering, bounded drain, partial WKC");
  return 0;
}
