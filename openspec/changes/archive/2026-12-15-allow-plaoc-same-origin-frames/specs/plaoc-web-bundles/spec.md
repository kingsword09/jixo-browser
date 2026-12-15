## ADDED Requirements

### Requirement: Embed same-origin application documents

The verified www host SHALL allow a document in the application profile to embed another document from the same application origin and SHALL reject embedding through unrelated or opaque ancestors.

#### Scenario: Load a same-origin child

- **WHEN** a frontend opens its own HTML document in an iframe
- **THEN** the child can run scripts, exchange messages and read the application's existing origin storage

#### Scenario: An ancestor lacks the application origin

- **WHEN** an opaque ancestor attempts to embed a verified child document
- **THEN** the child cannot run its application script in that frame

#### Scenario: Browser management pages

- **WHEN** the profile requests browser or installation manager chrome
- **THEN** the internal page still prohibits framing
