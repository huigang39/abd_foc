    const DriveCommand *request = &drive_state->motion_request;
    const bool start = drive_state->motion_requested && request->mode == cmd->mode;
