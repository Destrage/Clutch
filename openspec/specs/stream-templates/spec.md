# stream-templates Specification

## Purpose

How the ready-made stream templates (Starting Soon, Live, Be Right Back and Ending scenes) are laid
out for the shape of the canvas they are added to, and which canvas shapes a new setup can be made
in from one.

## Requirements

### Requirement: Wide Template Layouts
Every stream template SHALL have a layout for wide canvases, for each of its scenes, with and
without a camera. The system SHALL use it when a template is added to a canvas wider than 2:1. The
backgrounds SHALL cover the whole canvas, and camera, chat and name plate spots SHALL keep their
shape and match the frames drawn for them.

#### Scenario: Template on an ultrawide canvas
- **WHEN** the user adds a template to a 3440 × 1440 canvas
- **THEN** its scenes fill the canvas and the camera sits inside its frame

#### Scenario: Wider than the layout
- **WHEN** the user adds a template to a 3840 × 1080 canvas
- **THEN** nothing is stretched and the background covers the whole canvas

### Requirement: Ultrawide Setup From a Template
A new setup made from a template SHALL be available in ultrawide, besides horizontal, vertical and
both, in the app and over the remote API.

#### Scenario: New ultrawide setup
- **WHEN** the user makes a new setup from a template and picks Ultrawide 21:9
- **THEN** the setup has one 2560 × 1080 canvas with the template's four scenes in the wide layout
