---
name: Vault Desktop
description: A desktop vault client drawn as a railway line map, where a folder path is a route and yellow marks where you are.
colors:
  enamel-blue: "#14286e"
  enamel-blue-deep: "#0e1d54"
  enamel-blue-raised: "#243a86"
  enamel-line: "#33498f"
  enamel-text: "#ffffff"
  enamel-text-muted: "#bcc7ee"
  here-yellow: "#ffd21f"
  here-ink: "#101a45"
  paper: "#ffffff"
  header-tint: "#eef1fa"
  ink: "#111a3d"
  ink-muted: "#525c7c"
  rule: "#d5dbee"
  field-line: "#7a85ab"
  action-hover: "#1f3a96"
  selected-row: "#dbe4fd"
  hover-row: "#f4f6fc"
  search-hit: "#b3c7ff"
  focus: "#2f57d6"
  danger: "#b3151d"
  danger-tint: "#fdeced"
  line-red: "#d8232a"
  line-green: "#0b8a55"
  line-sky: "#1478c8"
  line-orange: "#c75a00"
  line-violet: "#7a45c9"
  shell-line-red: "#ff6a63"
  shell-line-green: "#35cf92"
  shell-line-sky: "#62bdff"
  shell-line-orange: "#ff9d4d"
  shell-line-violet: "#c3a1ff"
  dark-enamel-blue: "#101f58"
  dark-enamel-blue-deep: "#0a153f"
  dark-enamel-blue-raised: "#1f3272"
  dark-enamel-line: "#2b3f80"
  dark-paper: "#0f1530"
  dark-header-tint: "#161e40"
  dark-ink: "#e9edfb"
  dark-ink-muted: "#a5afd0"
  dark-rule: "#2a3560"
  dark-field: "#0b1026"
  dark-field-line: "#6d7db0"
  dark-action: "#c9d4ff"
  dark-action-hover: "#e2e8ff"
  dark-selected-row: "#26356f"
  dark-hover-row: "#18214a"
  dark-search-hit: "#3f58b8"
  dark-focus: "#9db4ff"
  dark-danger: "#ff8f8b"
  dark-danger-tint: "#3d1a2a"
typography:
  place-title:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "25px"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "-0.01em"
  item-title:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "23px"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "-0.01em"
  dialog-title:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "19px"
    fontWeight: 700
    lineHeight: 1.2
  one-time-code:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "21px"
    fontWeight: 650
    letterSpacing: "0.02em"
    fontFeature: "tnum"
  value:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.4
  body:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.4
  label:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "13px"
    fontWeight: 600
    lineHeight: 1.4
  key-hint:
    fontFamily: "'Archivo Variable', sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.4
    fontFeature: "tnum"
  secret:
    fontFamily: "'Cascadia Mono', Consolas, ui-monospace, monospace"
    fontSize: "13.5px"
    fontWeight: 400
    lineHeight: 1.4
rounded:
  count: "4px"
  pill: "5px"
  control: "6px"
  floating: "8px"
  dialog: "10px"
components:
  button:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0 13px"
    height: "34px"
  button-hover:
    backgroundColor: "{colors.hover-row}"
  button-primary:
    backgroundColor: "{colors.enamel-blue}"
    textColor: "{colors.enamel-text}"
    rounded: "{rounded.control}"
    padding: "0 13px"
    height: "34px"
  button-primary-hover:
    backgroundColor: "{colors.action-hover}"
  button-danger:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.danger}"
    rounded: "{rounded.control}"
    padding: "0 13px"
    height: "34px"
  button-danger-hover:
    backgroundColor: "{colors.danger-tint}"
  icon-button:
    textColor: "{colors.ink-muted}"
    rounded: "{rounded.control}"
    size: "30px"
  input:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "7px 10px"
  global-search:
    backgroundColor: "{colors.enamel-blue-raised}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "34px"
  place-row:
    textColor: "{colors.enamel-text}"
    rounded: "{rounded.pill}"
    padding: "0 4px 0 7px"
    height: "28px"
  place-row-hover:
    backgroundColor: "{colors.enamel-blue-raised}"
  place-row-here:
    backgroundColor: "{colors.here-yellow}"
    textColor: "{colors.here-ink}"
  item-row:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    padding: "0 20px"
    height: "40px"
  item-row-hover:
    backgroundColor: "{colors.hover-row}"
  item-row-selected:
    backgroundColor: "{colors.selected-row}"
  route-count:
    backgroundColor: "{colors.rule}"
    textColor: "{colors.ink}"
    rounded: "{rounded.count}"
    padding: "0 5px"
  route-count-here:
    backgroundColor: "{colors.here-yellow}"
    textColor: "{colors.here-ink}"
  filter-chip:
    backgroundColor: "{colors.header-tint}"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: "3px 9px"
---

# Design System: Vault Desktop

## Overview

**Creative North Star: "The Line Map"**

A folder path is a route. Each vault is a coloured line, each folder a stop on it, and the current place is the one stop lit yellow. The same drawing appears as a branching tree in the sidebar and as a straight route above the list, so location is always visible and always clickable.

The material is enamel station signage around a ruled timetable: a deep blue shell on the title bar and sidebar, flat white (or night blue) working panes, one grotesque typeface, thin rules between rows. It is dense and quiet because the job is short: find a login, copy it, leave.

This look was chosen by the agent, after the user asked it to pick one for the prototype and said they would review options later. It describes the shipped prototype accurately, but it is not yet a user-approved identity and is open to change after that review. The other candidates are in `.impeccable/mocks/decision/`.

**Key Characteristics:**

- Blue shell in both themes; content panes switch between light and dark.
- Thick coloured lines and round stops as the main graphic device.
- Yellow used as a locator, not as decoration.
- Ruled rows and stable columns, with no cards.
- One typeface, with monospace reserved for secrets.

## Colors

Deep signage blue and blue-tinted neutrals, a single yellow locator, and a set of line colours that identify vaults.

Token names below are the light values. Each `dark-*` token in the frontmatter is the dark counterpart of the same name; `dark-action` replaces Enamel Blue as the primary button fill. Yellow, its ink and the shell text are identical in both themes.

### Primary

- **Enamel Blue** (#14286e): the sidebar, and the primary button in light. **Enamel Blue Deep** (#0e1d54) is the title bar and toast; **Enamel Blue Raised** (#243a86) is shell hover and the global search field.

### Secondary

- **Here Yellow** (#ffd21f) with **Here Ink** (#101a45): the current sidebar place, the last stop on the route and its match count. Inside the blue shell it is also the focus outline, where the normal focus blue would not show.

### Tertiary

- **Line Red, Green, Sky, Orange, Violet**: vault identity. Each has two values: `line-*` for light panes and a brighter `shell-line-*` for the blue shell. Dark panes use the brighter values too.

### Neutral

- **Paper** (#ffffff) and **Header Tint** (#eef1fa): working panes; and the list header, dialog footers and grouped controls.
- **Ink** (#111a3d) and **Ink Muted** (#525c7c): text; and labels, metadata and resting icons.
- **Rule** (#d5dbee) and **Field Line** (#7a85ab): dividers and quiet counts; and control borders and the neutral "All vaults" line.
- **Selected Row** (#dbe4fd), **Hover Row** (#f4f6fc), **Search Hit** (#b3c7ff): the three blue tints for list state.
- **Focus** (#2f57d6) and **Danger** (#b3151d, on Danger Tint #fdeced): focus outlines and splitter hover; and destructive actions and errors.

### Named Rules

**The You Are Here Rule.** Solid yellow means only the current place or stop. A selected item, a search hit, a favorite or a primary button is never yellow.

**The One Line Rule.** A vault has one line colour, and it follows the vault everywhere: tree, route, list discs, search results, item detail and unlock screen. Shared collections ride the line of the account that holds them. There are five colours, so a sixth vault repeats one; the name beside the disc carries the difference. There are five colours, so a sixth vault repeats one; the name beside the disc carries the difference.

**The Blue Tint Rule.** Selection and search matches are blue tints. In a selected row, muted text is strengthened towards Ink so it stays readable.

## Typography

**Body Font:** Archivo Variable (with sans-serif), bundled with the app
**Secret Font:** Cascadia Mono (with Consolas, ui-monospace, monospace)

**Character:** A sturdy sign-lettering grotesque at interface sizes. Hierarchy comes from weight more than size, within a narrow 12px to 25px range.

### Hierarchy

- **Place title** (700, 25px, 1.2, -0.01em): the name of the current place, and lock screens.
- **Item title** (700, 23px, 1.2, -0.01em): the open item. The editor heading is slightly smaller, at 21px.
- **Dialog title** (700, 19px, 1.2): dialogs and empty states.
- **One-time code** (650, 21px, tabular): the live code, split into two groups of three.
- **Value** (400, 15px, 1.4): field values in the detail pane. Vault names are the same size in bold.
- **Body** (400, 14px, 1.4): rows, controls and prose. Item names use 600; the current place uses 650; organizations use 700. Prose stops at 65ch.
- **Label** (600, 13px): field labels and column headers, in sentence case.
- **Key hint** (400, 12px, tabular): shortcuts and demo status. Sidebar counts are 12.5px.
- **Secret** (400, 13.5px, monospace): revealed passwords and keys.

### Named Rules

**The Tabular Rule.** Counts, ages, codes and countdowns use tabular figures so they do not shift as they change.

## Layout

A 50px title bar spans the window above three panes: sidebar (292px by default), list (the remaining width) and detail (420px by default). The user can drag the sidebar between 220px and 440px and the detail between 340px and 620px; widths are saved.

The list header stacks place title, route bar, then scoped search with its filters. Item columns never reorder: type icon (24px), name, username, location (1.35 : 1 : 1.1) and age (62px), with 12px gaps and 20px side padding. Rows are 40px, or 32px in compact mode. Detail content has 22px side padding, and copy buttons align on its right edge.

Sidebar rows are 30px, with a 17px indent per level. Global search sits centred in the title bar at up to 560px.

- **901px to 1120px:** the sidebar caps at 250px and the detail at 350px; dragging is off.
- **900px and below:** one pane at a time. The sidebar becomes a drawer, and the detail replaces the list with a Back button.
- **List pane at 560px or less:** location and age columns drop out, and location moves to a second line under the name.

**The Fixed Column Rule.** Controls and columns keep their positions between places, searches and states. Quick copy icons overlay the row end on hover and never push content.

## Elevation & Depth

Flat at rest. Panes are separated by tone and 1px rules; only things that float over the window cast a shadow.

### Shadow Vocabulary

- **Floating** (`0 12px 32px -8px rgb(10 18 60 / .35)`): dialogs, search palette, context menu, toast, bulk action bar and the narrow drawer. Dark uses `0 12px 32px -8px rgb(0 0 0 / .7)`.

Dialogs and the palette dim the window with a translucent navy backdrop.

## Shapes

Gently rounded and small: 4px for counts, 5px for sidebar places and chips, 6px for controls, 8px for menus and toasts, 10px for dialogs. Rows and panes are square.

The recurring form is the line and stop:

- **Lines** are 4px on the vault trunk and the route, and 3px on branches, which leave the trunk through a rounded elbow.
- **Vault** is a large ring. A white centre means unlocked; a hollow centre means locked.
- **Folder** is a round stop: ringed with a white centre when it has children, solid line colour when it does not.
- **Organization** is a small rounded square, so shared places differ from personal folders by shape as well as by icon.
- **Disc** is the 14px ring that carries a vault's colour into lists and detail (11px or 12px in rows).

Icons are Lucide outlines, usually 15px to 18px.

## Components

### Buttons

Compact and plainly labelled, usually with a leading icon.

- **Default:** paper fill, 1px Field Line border, 34px high, weight 600. Hover uses Hover Row with a darker border; active uses Rule.
- **Primary:** Enamel Blue with white text in light, pale blue (#c9d4ff) with dark ink in dark.
- **Danger:** red text and border on paper; the tint appears on hover.
- **Icon button:** 30px square, muted, with a tinted hover and an accessible name.
- **States:** a 2px focus outline offset 2px. Disabled buttons drop to 50% opacity and disabled icons to 40%.

### Chips

Search filter suggestions such as `type:card`: Header Tint fill, 1px Rule border, 13px. Hover darkens the border. Clicking one adds its text to the query.

### Inputs

Field fill (Paper in light, #0b1026 in dark), 1px Field Line border and 6px radius. Focus is a 2px outline drawn over the border. The scoped search is 36px high and names its scope in the placeholder ("Search in Network").

### Navigation

One sidebar with a line per vault. Personal folders branch first; organizations follow as square stops with a people icon and their collections beneath. The current place is a yellow pill with a yellow stop. Hover uses Enamel Blue Raised. A valid drop target turns white with dark ink, which keeps it distinct from the current place.

### Item Rows

Ruled, single-line rows with the name in 600 and everything else muted. Selection fills the row. When a list mixes vaults, a disc in the vault's line colour precedes the location. Copy icons appear on hover.

### Route Bar

The signature component. It draws the current scope from "All vaults" down to the current place, with 18px stops on a 4px line. While a search is active, every stop shows its live match count, and clicking an earlier stop widens the search to it. At "All vaults", each vault branches off the neutral trunk; a locked vault shows a lock instead of a count. The yellow stop slides along the line when the place changes (240ms).

### Search Palette

A 760px dialog near the top of the window: an 18px borderless query, filter chips, 40px results with vault discs, a notice for each locked vault that was not searched, and a footer naming what Enter will do.

### Field Rows

Ruled rows at least 62px high, with a small label over the value and a labelled Copy button on the right. Hidden values show dots until revealed.

### Toast

Enamel Blue Deep with white text, 74px above the bottom edge. It confirms copies and changes, and offers Undo when the change can be reversed.

### Motion

Short and functional: 120ms to 160ms for hover and chevrons, 220ms to 240ms with a decelerating curve for the toast and the route stop. Under reduced motion, CSS transitions and animations are cut to near zero and the route stop does not slide.

## Do's and Don'ts

### Do:

- **Do** reserve solid Here Yellow (#ffd21f) for the current place or stop.
- **Do** set `data-line` on a vault's container and draw with `--l` in panes or `--sl` in the shell, so contrast is right in both themes.
- **Do** show Selected Row for selection and Search Hit for matches, in both themes.
- **Do** design and check light and dark together. The app follows Windows by default, and neither theme is a fallback.
- **Do** pair line colour with a vault name, place path or tooltip, so colour is never the only cue.
- **Do** say which locked vaults were not searched.

### Don't:

- **Don't** give a second colour to a vault, or draw it in different colours on different screens.
- **Don't** use yellow for primary actions, badges, warnings or favorites.
- **Don't** move or reorder columns and controls in response to state.
- **Don't** put rows or fields in cards, or add shadows to anything that does not float over the window.
- **Don't** use monospace for ordinary text; it signals a secret or key.
