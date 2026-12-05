---
name: Timekeeper
description: Restrained teal and navy work ledger for time tracking and invoicing.
colors:
  teal: "#126a65"
  teal-dark: "#0c504d"
  sidebar: "#163e43"
  nav-selected: "#d9eeea"
  ink: "#172e36"
  muted: "#536771"
  ground: "#f1f5f7"
  surface: "#ffffff"
  line: "#dce4e8"
  field-border: "#bac9d0"
  focus: "#bd741b"
  timer-background: "#fff2d9"
  timer-text: "#75460c"
  paid-background: "#e1f1e9"
  paid-text: "#236342"
  sent-background: "#e1ecfb"
  sent-text: "#335b8c"
  error-background: "#fff2f1"
  error-text: "#92272b"
typography:
  headline:
    fontFamily: "Public Sans, sans-serif"
    fontSize: "32px"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-1px"
  title:
    fontFamily: "Public Sans, sans-serif"
    fontSize: "19px"
    fontWeight: 650
    letterSpacing: "-0.3px"
  body:
    fontFamily: "Public Sans, sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: "Public Sans, sans-serif"
    fontSize: "14px"
    fontWeight: 600
rounded:
  badge: "5px"
  field: "7px"
  control: "8px"
  timer: "12px"
  surface: "14px"
spacing:
  compact: "8px"
  small: "12px"
  medium: "16px"
  large: "24px"
  panel: "26px"
  desktop-gutter: "44px"
components:
  button-primary:
    backgroundColor: "{colors.teal}"
    textColor: "{colors.surface}"
    rounded: "{rounded.control}"
    padding: "10px 15px"
  button-primary-hover:
    backgroundColor: "{colors.teal-dark}"
  button-secondary:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "10px 15px"
  input:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.field}"
    padding: "10px 12px"
  navigation-selected:
    backgroundColor: "{colors.nav-selected}"
    textColor: "{colors.sidebar}"
    rounded: "{rounded.control}"
    padding: "12px 14px"
  badge-paid:
    backgroundColor: "{colors.paid-background}"
    textColor: "{colors.paid-text}"
    rounded: "{rounded.badge}"
    padding: "4px 9px"
  surface:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.surface}"
  active-timer:
    backgroundColor: "{colors.timer-background}"
    textColor: "{colors.timer-text}"
    rounded: "{rounded.timer}"
    padding: "17px 23px"
---

# Design System: Timekeeper

## Overview

The approved interface is a readable work ledger: restrained, precise and task-focused. Deep teal navigation anchors a cool blue-gray workspace; white record surfaces and blue-black text keep time and financial information easy to scan.

Approved by Kris on December 4, 2026. This records the implementation, not a redesign. The global stylesheet remains authoritative; frontmatter names do not introduce new CSS variables.

**Key Characteristics:**
- Restrained teal/navy identity with cool neutral work surfaces.
- One Public Sans family with clear hierarchy and tabular numeric values.
- Responsive navigation and ledger layouts that preserve task context.

## Colors

### Primary

Deep teal identifies actions and links; dark teal supplies button hover. Teal-navy anchors navigation and desktop login. Selected navigation uses pale teal with dark text.

### Neutral

Use `ink` for text, `muted` for supporting text, `ground` for the workspace and `surface` for records. Fine `line` dividers separate rows; stronger `field-border` marks editable fields.

### Semantic States

Amber marks the timer, keyboard focus and sync warnings/conflicts. The earlier "amber only for running timer" shorthand must not erase these functional states. Paid is green, sent is blue, and errors are red; these are semantic, not decorative accents.

**The Meaningful Color Rule.** Pair state color with readable text; never substitute color alone for timer, invoice or sync status.

## Typography

Public Sans is locally bundled (variable weights 100-900). Phone headings reduce to (27px), tracking (-0.8px); supporting text uses (12-15px). Standard buttons and labels use (14px).

Elapsed time uses (25px), phone (23px); report totals use (32px), phone (28px). The login story alone uses (48px).

**The Numeric Alignment Rule.** Use tabular numerals for durations, totals and financial columns; right-align monetary amounts.

## Layout

Desktop: fixed sidebar (230px), main maximum width (1440px), padding (38px 44px 80px). At widths up to (1200px), sidebar narrows to (192px), gutters to (26px), and timer/invoice side panels stack.

At widths up to (700px): five-item bottom navigation with safe-area padding, main padding (27px 16px 112px), stacked forms and invoice records. Account & Sync stays in the topbar. From (1450px), the timer summary widens and entry actions move beside the record.

The phone Time screen is capture-first: compact date navigation, project/task selectors with adjacent quick-add controls, expandable notes and manual/timer actions. Saved entries open in a separate in-page view; returning preserves the draft. Ordinary capture fits one screen, with a compact running-timer banner. Expanded forms, errors, keyboard and larger text may scroll rather than clip. Time uses tighter main padding (8px 16px, safe-area-aware bottom clearance) and form padding (10px); other destinations keep their existing spacing. Desktop retains its week strip and ledger.

Keep the timer above destination content. Distinguish loading, empty, error and conflict states. Scroll detailed report tables rather than crushing financial columns.

## Elevation & Depth

Record surfaces use tonal layering and borders, not shadows. Selected segments use (`0 2px 4px #18334414`); discard dialogs use (`0 16px 60px #153e3840`) and backdrop (`#17343d66`).

**The Quiet Surface Rule.** Keep routine record containers flat; reserve elevated treatment for the existing selected-control and dialog roles.

## Shapes

Use frontmatter radii; phone surfaces reduce to (12px). Organize records with dividers, not a card per field. Icons use (20px), stroke (1.7), rounded caps and joins.

## Components

### Buttons

Primary: teal/white. Secondary: white with a fine border. Quiet: transparent fill/border. Standard minimum height (44px), weight (600), icon gap (8px); compact actions currently use (36px). Disabled: opacity (0.5), not-allowed cursor.

Hover darkens the primary fill; buttons also apply brightness (0.97) when enabled. Keyboard focus uses an amber outline (3px) offset (3px), not a removed outline. Background and border transitions last (120ms); reduced-motion preference disables transitions and animations.

### Inputs / Fields

Persistent associated labels and hints, white fill, stronger borders, minimum height (45px), padding (10px 12px). Disabled: ground fill/muted text. Errors are distinct alerts with optional retry, not empty states.

### Navigation

Desktop links have icons and text, padding (12px 14px) and a pale-teal selected state with weight (700). Hover uses a lighter dark-teal background (`#245156`). Mobile links stack icons over (12px) labels. Preserve the keyboard skip link and visible focus.

### Chips / Statuses

Invoice badges are compact, softly rectangular text labels (12px, weight 600). Paid and sent use their semantic colors; draft/default uses a neutral fill. Status selectors retain readable status text and native form behavior.

### Cards / Containers

White surfaces have a fine border, broad rounded corners and clipped overflow. Section headers and record rows use divider lines and typical horizontal padding (26px), reducing to (18px) on phones. Weekly summaries use a muted blue-gray fill rather than a shadow.

### Active Timer

The running timer is an amber, bordered horizontal banner with a tabular elapsed value and stop action. It wraps on phones and stays visible across destinations, preserving awareness of time being recorded.

## Do's and Don'ts

### Do:
- Do preserve the approved teal/navy identity and locally bundled Public Sans.
- Do retain numeric alignment, readable row spacing and explicit status text.
- Do preserve visible focus, associated labels and reduced-motion behavior.
- Do keep the running timer visible and stack forms and financial records on phones.

### Don't:
- Don't redesign the interface as part of documentation maintenance.
- Don't use decorative shadows on routine record surfaces.
- Don't conflate failed loading with empty records or imply sync succeeded without evidence.
- Don't replace percentage discounts with the mockup's amount-based demonstration or populate production with preview records.
