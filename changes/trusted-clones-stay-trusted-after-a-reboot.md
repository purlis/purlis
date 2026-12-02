### Fixed

- **Trusted clones stay trusted after a reboot.** A clone's key named its disk by the device
  number macOS hands out at each mount, so after a reboot or a remount every trusted clone could
  read as untrusted, and chats got no GitHub access until Trust these clones was pressed again.
  The key now names the disk by its volume UUID. A clone's trust, confirmed repos and own grants
  kept under its older key move to the new one once, and only where the clone's path and inodes
  are still the same.
