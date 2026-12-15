# Roadmap

Platform support in CPUI and the work planned after it. For the changes in each version,
see the [changelog](../CHANGELOG.md).

## Platforms

| Platform | Minimum version | Status |
|---|---|---|
| macOS | 13 | Verified |
| Windows | 10 | Verified |
| Linux | glibc 2.28 | Verified |
| iOS | 16 | Experimental; verified in the simulator |
| Android | 8 (API 26) | Experimental; verified in the emulator |

iOS and Android come with an Xcode project and a Gradle project for packaging an app; see
[Distribution](distribution.md).

## Planned

The items are listed in order of priority.

### Phones on devices

Running iOS and Android applications on real devices, so that both platforms leave the
experimental status.

### Extensions

These items are independent of each other and are scheduled as needed:

- mirroring the interface for right-to-left languages (shaping and bidirectional text are
  already supported);
- formatting numbers and dates by region;
- more image formats, and more icons;
- multi-finger gestures beyond pinching to zoom;
- blur effects beyond shadows;
- an inspector laid over the window during development: layout bounds, widget identities, frame
  times, redrawn areas, and theme tokens that can be changed while running;
- unstyled base widgets that provide only focus, keyboard and accessibility behavior;
- embedding GPU content such as video as a child layer;
- native integration as optional crates: system menus, deep links, and file pickers on
  phones. Notifications are available in `cpui-notify` (see [Notifications](notifications.md)),
  and keeping to a single instance, global shortcuts and tray icons in `cpui-desktop` (see
  [Desktop integration](desktop.md));
- more widgets.
