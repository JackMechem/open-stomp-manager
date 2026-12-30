The shells this Manager comes with (`fw_shell.rs` `INCLUDED`), for the Shells page's Library. Built from
`firmware/sdk/shell/shells/` in open-stomp-firmware:

    python3 tools/osshell.py build firmware/sdk/shell/shells/stage.h -o stage.osshell

Build them again when the firmware's shell ABI changes, and raise the shell's version when it changes: the pedal's copy is
offered an update when its version is lower.
