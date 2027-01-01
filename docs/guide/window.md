# The window

## The scene

The ship and its world were rendered with Blender from the files in [art](../../art). Dark themes
show them in the evening, light themes in the morning.

With a graphics card the scene moves. Vapour drifts after a move of the pointer. The ship takes off
when a device accepts, flies while the files travel and lands on the terrace of the device. A device
that sends lands its own ship on yours.

The moving scene needs Vulkan, Metal or DirectX 12. Without them the processor draws the window,
because iced leaves shapes out with OpenGL. Each scene is then a still picture. `WGPU_BACKEND`
overrides this choice. When the frames of a moving scene are too slow for the graphics card, the
scene also stays still until Tetrapod starts again. With reduced motion or in high contrast, each
scene is a still picture too.

## Preferences

The name of the program at the top left opens Preferences. `Ctrl+,` opens and closes them. They
hold who can send, folders, limits, known devices, the port, the Colony themes, text size, high
contrast, a dyslexia-friendly font, reduced motion and the language, English or French.

Everything can be done with the keyboard. Preferences, General lists the keys. On macOS, Cmd takes
the place of Ctrl.
