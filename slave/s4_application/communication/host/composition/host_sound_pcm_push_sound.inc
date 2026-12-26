        {
            const uint32_t axis_bits = (uint32_t)(values[11] - SOUND_PCM_PDO_MAGIC_BASE) & 7u;
            const uint32_t hdr = raw_values[12];
            const uint32_t count = hdr & 0x1fu;
            const bool pcm_active = ((hdr >> 5) & 1u) != 0u;
            const uint32_t rate_code = (hdr >> 6) & 3u;
            const uint32_t sample_rate_hz = rate_code == 1u   ? 12000u
                                            : rate_code == 2u ? 8000u
                                            : rate_code == 3u ? 24000u
                                                              : 16000u;
            const float amp_a =
                fminf(drive_config->current.current_limit_a, (float)((hdr >> 8) & 0xffffu) * 1e-3f);
            const uint32_t gen = (hdr >> 24) & 0xffu;
            const uint32_t pcm_flags =
                (pcm_active ? SOUND_PCM_FLAG_ACTIVE : 0u) |
                ((axis_bits & 1u) ? SOUND_PCM_FLAG_TORQUE_AXIS : 0u) |
                ((axis_bits & 2u) ? SOUND_PCM_FLAG_SPLIT_AXIS : 0u);
            uint8_t pcm_bytes[SOUND_PCM_PDO_MAX_BYTES];
            const uint32_t words[6] = {raw_values[6],
                                       raw_values[7],
                                       raw_values[8],
                                       raw_values[9],
                                       raw_values[13],
                                       raw_values[14]};
            for (unsigned w = 0u; w < 6u; ++w) {
                pcm_bytes[w * 4u + 0u] = (uint8_t)(words[w] & 0xffu);
                pcm_bytes[w * 4u + 1u] = (uint8_t)((words[w] >> 8) & 0xffu);
                pcm_bytes[w * 4u + 2u] = (uint8_t)((words[w] >> 16) & 0xffu);
                pcm_bytes[w * 4u + 3u] = (uint8_t)((words[w] >> 24) & 0xffu);
            }
            *reference = (SoundReference){0};
            host_state->sound_pcm_owned = pcm_active;
            sound_pcm_push_pdo(sample_rate_hz, pcm_flags, gen, amp_a, pcm_bytes, count);
        }