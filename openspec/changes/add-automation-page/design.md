# Design: add-automation-page

## Page, not a bigger dialog
Clips and Montages moved from dialogs to pages for the same reason: they are places you work in
for a while, not quick settings. A page keeps the live preview one click away (Studio in the
sidebar) and uses the full window, which the nested If editor needs.

## What stays in the studio
While live, changing `game` and pressing Apply has to be quick and next to the preview, so the
dock stays, cut down to values. Structure (creating, renaming, types, options) moves to the
page, where there's room to show it instead of hiding it in a popup.

## Add menus
The trigger and step buttons are already three and four rows and grow with every new kind.
One "Add" button with a grouped menu (Scenes and sources, Outputs, Variables, Sounds, Flow) keeps
the editor short and scales.
