#include "flash_io.h"

bool flash_partition_bounds(const FlashIo *io,
                            FlashPartition partition,
                            uint32_t offset,
                            size_t bytes,
                            bool writing,
                            uint32_t *address) {
    if (!io || !bytes || (unsigned)partition >= (unsigned)FLASH_PARTITION_COUNT)
        return false;
    const FlashPartitionSpec *spec = &io->partitions[partition];
    if (!spec->bytes || (writing && !spec->writable))
        return false;
    if (offset >= spec->bytes || bytes > (size_t)(spec->bytes - offset))
        return false;
    if (address)
        *address = spec->address + offset;
    return true;
}

bool flash_read(
    const FlashIo *io, FlashPartition partition, uint32_t offset, void *data, size_t bytes) {
    uint32_t address = 0u;
    if (!io || !io->read || !data)
        return false;
    if (!flash_partition_bounds(io, partition, offset, bytes, false, &address))
        return false;
    return io->read(io->context, address, data, bytes);
}

bool flash_write(
    const FlashIo *io, FlashPartition partition, uint32_t offset, const void *data, size_t bytes) {
    uint32_t address = 0u;
    if (!io || !io->write || !data)
        return false;
    if (!flash_partition_bounds(io, partition, offset, bytes, true, &address))
        return false;
    const FlashPartitionSpec *spec = &io->partitions[partition];
    if (spec->program_bytes &&
        ((offset % spec->program_bytes) != 0u || (bytes % (size_t)spec->program_bytes) != 0u))
        return false;
    return io->write(io->context, address, data, bytes);
}

bool flash_erase(const FlashIo *io, FlashPartition partition, uint32_t offset, uint32_t bytes) {
    uint32_t address = 0u;
    if (!io || !io->erase)
        return false;
    if (!flash_partition_bounds(io, partition, offset, (size_t)bytes, true, &address))
        return false;
    const FlashPartitionSpec *spec = &io->partitions[partition];
    if (spec->erase_bytes &&
        ((offset % spec->erase_bytes) != 0u || (bytes % spec->erase_bytes) != 0u))
        return false;
    return io->erase(io->context, address, bytes);
}
