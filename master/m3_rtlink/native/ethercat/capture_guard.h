#ifndef CAPTURE_GUARD_H
#define CAPTURE_GUARD_H

#include <stdint.h>

int ethercat_capture_failure(void);
int ethercat_capture_conflict(void);
int ethercat_capture_check_primary(unsigned listen_ms, char *detail, int capacity);
void ethercat_capture_details_primary(char *data, int capacity);
const char *ethercat_backend_label(void);

#endif
