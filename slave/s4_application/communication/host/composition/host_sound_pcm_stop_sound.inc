    if (host_state->sound_pcm_owned) {
        host_state->sound_pcm_owned = false;
        sound_pcm_stop_pdo();
    }