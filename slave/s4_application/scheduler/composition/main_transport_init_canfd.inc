canfd_transport_init(
    &canfd_transport,
    &sdo,
    drive.config.canfd_node_id ? (uint8_t)drive.config.canfd_node_id : (uint8_t)BOARD_CANFD_NODE_ID,
    drive.config.canfd_nominal_bps ? drive.config.canfd_nominal_bps : BOARD_CANFD_NOMINAL_BPS,
    drive.config.canfd_data_bps ? drive.config.canfd_data_bps : BOARD_CANFD_DATA_BPS);
