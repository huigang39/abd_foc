#if defined(__ARMCC_VERSION)
__asm(".global __use_no_semihosting\n");
__asm(".global __ARM_use_no_argv\n");

void _sys_exit(int status) {
    (void)status;
    for (;;)
        __asm volatile("wfi");
}

void _ttywrch(int character) {
    (void)character;
}

char *_sys_command_string(char *command, int length) {
    (void)length;
    return command;
}
#endif
