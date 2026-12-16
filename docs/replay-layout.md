# Arrange the Replay screen

Open a saved recording, then choose a layout above the panes. Each pane has a view picker. All visible views follow the same replay time. Changing the layout leaves playback at the selected instant.

| Layout | Views |
| --- | --- |
| 3D + overview | Recorded flight above the recorded system overview |
| Cameras + graphs | Up to two saved feeds alongside the report graphs. On a phone, Stack shows one feed above the graphs. |
| Single view | One recorded view, with a picker to change it |

On first use, a recording with flight and overview opens with that pair. A static recording with available video and report graphs can open with Cameras + graphs. Otherwise Replay starts with an available view. A restored pane whose source is missing shows the reason and keeps its picker.

Closing a picker returns focus to the button that opened it. If you have already moved to another control, focus stays there. A divider can be adjusted right after saving.

## Edit a layout

Choose **Edit layout** and select a pane in the diagram. Change its view or split it left/right or top/bottom. Either child can be split again. To remove the selected pane, choose **Remove pane**. Its sibling keeps its contents and fills the space. **Cancel**, **Close** and Escape discard the draft.

Use the size buttons in the editor, drag the divider on the desktop, or focus it and press the matching arrow keys. Left and Right move a vertical divider. Up and Down move a horizontal divider. Home and End move it to the available limits. A screen reader announces the direction and the percentage for the first pane. The layout keeps enough space for both sides and restores the preferred proportions when the window grows.

Enter a name and choose **Save layout**. Named layouts appear under **My layouts** in the layout picker. Editing an existing named layout can update it or save a copy with a different name. This device also remembers the most recent layout, its proportions, the chosen views, the phone mode and the selected pane. Shared computers and independently installed devices each use their own app preference store. No recording identifier, media address, media contents or account credential is part of the layout preference.

## Show saved cameras

When saved video is available, **Cameras** shows the number of available feeds. Open it to see each feed and its recorded time range when supplied. **Show** adds a camera pane. **Hide** removes that feed’s panes and keeps the others in place. Hiding the final pane returns it to a recorded non-camera view or an unavailable-view message. Enter or Space toggles a focused feed. Escape closes the list and returns focus to the toolbar. Opening the list only displays the supplied index.

## Use a phone

**Stack** shows the views in reading order. **Swipe** shows one pane with its position. Use **Previous**, **Next**, or swipe the page counter between them. Dragging the map, a plot or the timeline stays within that view. Only the active page mounts its recorded content in Swipe. A wider window returns to the split arrangement.
