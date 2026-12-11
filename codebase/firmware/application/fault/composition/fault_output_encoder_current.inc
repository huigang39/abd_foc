    if (cmd->enable && control_mode_requires_feedback(cmd->mode))
        events |= FAULT_COMMAND;
