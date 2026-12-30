#ifndef PROCESS_RETRY_H
#define PROCESS_RETRY_H

#include "ethercat.h"
#include <string.h>

typedef struct {
    ec_idxstackT indices;
} EthercatProcessBatch;

static int ethercat_process_attempt(ecx_contextt *context,
                                    EthercatProcessBatch *batch,
                                    int timeout_us,
                                    int retry) {
    if (!retry) {
        memset(batch, 0, sizeof(*batch));
        if (ecx_send_processdata(context) <= 0)
            return -3;
        batch->indices = *context->idxstack;
        batch->indices.pulled = 0;
    } else if (retry == 2) {
        if (!batch->indices.pushed)
            return -3;
        *context->idxstack = batch->indices;
        for (unsigned i = 0; i < batch->indices.pushed; ++i) {
            ecx_setbufstat(context->port, batch->indices.idx[i], EC_BUF_TX);
        }
    } else {
        if (!batch->indices.pushed)
            return -3;
        *context->idxstack = batch->indices;
        for (unsigned i = 0; i < batch->indices.pushed; ++i) {
            if (ecx_outframe_red(context->port, batch->indices.idx[i]) < 0) {
                memset(batch, 0, sizeof(*batch));
                return -3;
            }
        }
    }
    return ecx_receive_processdata(context, timeout_us);
}

#endif
