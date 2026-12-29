## ADDED Requirements

### Requirement: Recording Only Sources
Settings → Recording SHALL let the user choose what the Record button records: the canvas, which is the
default, or only sources in their own files. With only sources, starting a recording in any way SHALL record
the sources that have "Record with every recording" on, and SHALL NOT write a file of a canvas. If none
of them can be recorded, the recording SHALL NOT start and a message SHALL say why.

#### Scenario: Only the webcam
- **WHEN** only sources are recorded, the webcam is marked and the user presses the record hotkey
- **THEN** one file is written, of the webcam, and the record timer runs

#### Scenario: Nothing marked
- **WHEN** only sources are recorded, no source is marked and the user clicks Record
- **THEN** nothing is recorded and a message says how to mark a source

#### Scenario: One of two is missing
- **WHEN** a marked webcam is unplugged and a marked game capture has a picture
- **THEN** the game is recorded and the message names the webcam

#### Scenario: Last source deleted
- **WHEN** the only source being recorded is deleted
- **THEN** its file is finished and the recording ends
