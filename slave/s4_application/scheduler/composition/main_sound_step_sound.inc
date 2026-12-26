if (task == TASK_SOUND) {
    const ProfilerSpan sound_span = profiler_task_begin();
    sound_step(&drive, now);
    profiler_task_end(PROFILER_TASK_SOUND, sound_span);
}
