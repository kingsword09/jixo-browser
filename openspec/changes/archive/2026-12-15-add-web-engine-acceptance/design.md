## Context

The Intel Mac research used local generated audio and video, a 52-case functional page, 18 presence checks, a separate WebGPU probe and an offline HTML5test snapshot. Use the same assertions on the actual application with its normal GPU configuration. A permission-sensitive API may be exposed and still fail a real user flow. The report must retain that distinction.

## Decisions

Start the application executable from its bundle with a disposable profile. The random loopback path is unique to each launch. Use two local HTTP origins for CORS tests. A page uploads its report, waits for acknowledgement and two animation frames, then signals the existing smoke-test completion title. Require a successful process exit. Keep the product launch flags restricted to the existing local acceptance interface. Record the binary SHA-256 and fixture hash with the results. Use the same fixture data for the eventual WKWebView build. Results of earlier sample applications stay separate.

## Boundaries

A complete measurement run can contain unsupported features, failures and timeouts. Report these separately from a broken harness. Check API exposure without opening permission prompts or accessing user devices. This suite is a compatibility sample and does not establish WPT or WebGPU CTS conformance.

## Verified result

The x86_64 CEF 156.0.35.0 product on macOS 13.7.8 completed all eight launches. Both rounds yielded 46 passes, four unsupported cases, one failure and one timeout across the 52 cases. Each returned 579 of 588 in the offline score. All four GPU assertions passed twice. Loopback TURN succeeded twice, reported independently of the no-relay test. Removing a required result from each type of report made the validator reject all four incomplete samples. See docs/macos-engine-acceptance.md and its linked JSON for details.
