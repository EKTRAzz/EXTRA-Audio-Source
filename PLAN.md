# EXTRA Audio · Windows EQ implementation handoff

Build a standalone Rust parametric EQ for supported playback on one explicitly selected Windows 11 x64 render endpoint. The first release decision is whether the actual driver permits a signed, endpoint-scoped Audio Processing Object (APO) to coexist with OEM effects and be removed cleanly. Start the offline EQ and the read-only Windows probe in parallel. Live support is **unverified** until the hardware gates below pass.

The supplied [preset](snippet.txt) defines the original settings. The [UI reference](UI-Reference.webp) defines the window layout. The app works offline, owns its DSP, and leaves Windows default and per-app routing alone. Microphone processing, virtual cables, external EQ engines, and simultaneous output targets are outside v1.

## Delivery sequence

| Milestone | Deliverable | Evidence needed to advance | If the check fails |
|---|---|---|---|
| M1 · Offline EQ | Portable parser, DSP, WAV test runner, Linux CI | Original fixture round-trips and the measured response agrees with an independent reference | Keep failing fixtures and reference curves. Hold live EQ processing. |
| M2 · Read-only Windows probe | CLI inventory of render IDs, formats, driver versions, existing effects and candidate deployment scope | Identify a documented attachment and rollback route for the VG279QE5A on the test PC, plus an independent comparison endpoint. Record signing prerequisites and unknowns. | Mark the target unsupported or unverified with the specific reason. Continue M1 and offline UI preview. |
| M3 · Signed pass-through trial | Rust COM DLL, signed lab package, scoped attach and uninstall trial after M2 | On authorized hardware, prove the APO loaded on the intended ID, passed PCM at unity, preserved OEM effects and left the second endpoint untouched. Compare baseline, installed and restored states. | Stop live integration. Restore owned changes and retain the inventory, signed package identity, measurements and rollback result. |
| M4 · Measured EQ and switching | Verified DSP publication, revocation and switch journal after M1 and M3 | Measure a conservative test filter once on A, followed by the preset in Protected mode at low volume. Then exercise switching with concurrent playback on two supported endpoints. | Keep B disabled on any uncertain switch. Report the last verified state and use the recovery procedure below. |
| M5 · Controller and UI | Resident controller, native single-window UI and CLI using the same operations | Verify edits, stale recovery, mode and bypass controls, UI close, driver change and reboot against the acceptance table. | Keep the last verified settings where authorized. Otherwise bypass and show the recovery state. |
| M6 · Release | Reproducible Windows build, signed installer and package, UI, CLI, controller, APO DLL, original TXT, recovery guide, hashes and licenses | Complete performance, soak, upgrade and uninstall checks on the target PC. Publish supported driver, formats and playback paths with measured results. | Classify the build as a prototype. List outstanding tests and hardware blockers. |

For each milestone record the revision, changed files, commands, actual outputs and unresolved failures. For hardware trials include Windows build, endpoint and driver identity, package signature, format, signal, capture point and baseline. Obtain authorization before elevation or service restart. Verify that the capture point observes the effect using a known test filter in M4. A loopback recording alone cannot establish where the signal was sampled.

## Implementation contracts

**Configuration.** Ship the bytes of `snippet.txt` as `presets/original.txt` and seed writable `config.txt` only on first use. Preserve both across upgrades. The active TXT owns preamp, filter parameters, order and enable flags. Device selection and gain mode are separate settings. Open TXT opens the active file in the system editor. Import previews a candidate. Save As exports a copy. Restore Original is explicit and backs up the working file before replacement.

| Action | Preview and playback behavior |
|---|---|
| Reload | Read and validate the entire current file. Display the candidate or a line-specific error. Playback keeps its accepted generation. |
| Apply | Revalidate the candidate against the current target and format. Commit it once if valid. Applying an imported preset explicitly saves the accepted file as the working TXT. An explicitly requested device change uses the switch transaction below. |
| Auto reload on save | Enabled by default. With an authorized endpoint, validate and commit a valid save once. Without one, update the preview only. When disabled, use Reload followed by Apply. |
| Device hint mismatch | Hold the existing binding and settings. Display the mismatch and allow explicit acceptance of the values for the current output or a separately confirmed device switch. |

**Parser and watcher.** Accept UTF-8 with optional BOM, CRLF or LF, blank lines and whole-line `#` comments. Accept an optional singleton `Device:`, a singleton `Preamp:` in dB, and numbered or unnumbered `Filter` lines in file order. Numbers are labels. Support ON/OFF, HPQ with Fc in Hz and Q, and PK/HSC with Fc, gain in dB and Q. Use limits of 64 KiB per file, 4 KiB per line and 64 filters. Reject malformed or unknown directives, duplicate singleton fields, nonfinite numbers, nonpositive Q, unstable coefficients, and Fc outside (0, Nyquist). Keep formatting and comments intact on reload. Watch the parent directory for atomic replace, rename and recreation. Debounce for 250 ms, retry transient sharing failures within a bounded window, and deduplicate accepted content for the same binding, format and mode. Revalidate on a format change. Keep partial writes out of playback.

**Signal path.** Use normalized transposed direct-form II biquads, double-precision coefficient calculation and independent per-channel state. Verify the high-shelf Q convention against an independent reference. Multiply samples by `10^(preamp_dB/20)` and cascade enabled filters in file order. Validate float PCM, channel layout, frame counts and buffer flags at the negotiated rate. Handle silence, filter tails, discontinuities, subnormals and nonfinite results. Allocate in lifecycle setup. Outside the callback, compute immutable coefficient banks and publish them through bounded lock-free storage with explicit lifetimes. Smooth gain and crossfade valid banks on the same authorized output. Keep allocation, blocking, file and registry access, synchronous logging, network and UI calls out of the callback.

**Gain modes.** Protected is the first-activation default. Find the maximum combined cascade magnitude in dB using a dense frequency sweep, boundary values and local peak refinement at the actual rate. Compute `trim_dB = min(0, -1 - (requested_preamp_dB + cascade_peak_dB))`. Apply requested preamp plus trim and display both. Original uses the file's preamp after acknowledgment of clipping risk. Neither mode rewrites the preset. Test transient and intersample peaks separately. A limiter is outside v1.

**Binding and status.** Enumerate render endpoints with `IMMDeviceEnumerator`. A privileged, ACL-protected binding owns at most one full opaque `IMMDevice::GetId`, verified identity evidence and a monotonic generation. A null binding authorizes no processing. Friendly names and the preset GUID are display hints. During APO initialization obtain the endpoint from the documented device collection for the negotiated initialization structure. Verify its full ID, direction, identity and binding off the real-time thread. Check revocation per instance on every callback. Unauthorized instances pass valid PCM unchanged, including in-place, out-of-place and silent buffers, with no filter tail. A changed ID requires reselection. The same ID can resume after revalidation.

The controller publishes validated settings through restricted, authenticated local IPC or a documented effect property store whose consistency has been demonstrated in M4. Keep privileged binding updates separate from ordinary file editing. Status reports the verified endpoint, accepted generation and runtime acknowledgment. Label pending previews, stale settings and uncertain recovery explicitly. On restart reconcile any switch journal first. Use a saved last-known-good snapshot only after validating its binding, format and generation. Otherwise bypass. Closing the UI leaves the controller and valid EQ running.

**Switch transaction.** Serialize and journal each operation. (1) Preflight B read-only while A continues playing. Report interruption or reboot requirements before confirmation. (2) Revoke A, publish a new disabled generation, and collect unity acknowledgments from every live A instance or verify host teardown. (3) Reset DSP state, remove only the owned association and verify restoration of A. (4) Attach B disabled, validate its identity, path, format and TXT, and check non-target effects. (5) Enable B only after all prior checks pass. If a crash, timeout or failed detach leaves A's state unknown, block B and report recovery required until reconciled. After a failed attach, roll back owned changes and remain unbound or explicitly reverify and restore A. Never infer revocation from elapsed time.

**Windows implementation.** Pin stable Rust 2024, Cargo.lock and the MSVC x64 target. Use portable DSP/config crates, a Rust COM cdylib for the APO, and separate endpoint/controller, installer, CLI and native Win32 UI components. Use windows-rs for COM/Win32 and SDK-derived Rust bindings for missing interfaces. Check class factory, DLL exports, layouts, vtables and buffer lifecycle against the SDK. Evaluate an endpoint effect first. Package with supported SDK/WDK INF, catalog and signing tools. Preserve OEM associations. Driver-wide attachment, driver binary edits, security bypasses and a handwritten C++ fallback are outside this design.

**User interface.** Follow the supplied light Win32 layout with a single output picker, TXT controls, read-only preamp, required response graph, scrollable filter table and status footer. Display requested and effective response from the DSP banks on a logarithmic frequency axis with a zero-dB line. Label the actual rate or the 48 kHz offline preview rate. Redraw on relevant settings, format or size changes. Include filter order, ON/OFF, type, Fc, gain and Q, plus mode and effective preamp. Support keyboard navigation, DPI scaling, native file dialogs and manual bypass independent of the TXT. Offer the VG279QE5A as a suggestion only when identifiable. Separate physical jacks sharing an endpoint cannot be selected independently. List RAW, exclusive, offload and encoded paths as unverified unless measured.

The CLI exposes `list-devices`, `status`, `open-config`, `import`, `reload`, `apply`, `export`, `bypass`, `select-device --id <exact-id>` and `diagnose`. The explicit `apply` command completes the same preview/commit workflow available in the UI.

## Acceptance and evidence

**All rows are pending.** These are release targets. Record the artifact and result for each row when the indicated milestone runs.

| Area | Milestone | Pass condition and evidence |
|---|---|---|
| Exact import | M1 | Byte comparison of shipped original against fixture. Parsed output has eight filters in order and +2.1 dB preamp. |
| TXT editing | M1 | Round-trip numbered and unnumbered filters, BOM, line endings, signed decimals, OFF, edits to all parameters and adding/removing filters. Exercise parser limits and line diagnostics. |
| Live reload | M5 | Normal and atomic saves commit once with UI closed. Invalid or partial saves retain last accepted generation. Trace manual Reload preview and subsequent Apply separately. |
| Device header | M5 | Missing hint uses the verified selection. Changed or imported hint produces a review prompt on mismatch. Binding and generation stay unchanged pending review. |
| Selection | M2/M4 | Record exact render IDs and Windows default/per-app routing before and after. Only one explicitly selected endpoint may process. |
| Switch A→B | M4 | During concurrent playback correlate measured outputs with revocation/teardown, detach and enable journal. A reaches unity and is detached before B processes. |
| Switch failure | M4 | Exercise unsupported candidate, revoke timeout, detach and attach failures, controller crash, duplicate requests and races. Record the recovery state with no dual activation. |
| Other outputs | M3/M4 | Compare effect inventories and audio before, during and after the trial. Non-target outputs retain their baseline configuration and signal with no added APO, gain, mute, filter or limiter. |
| Identity | M4 | Duplicate names remain distinguishable. Missing ID, changed ID, corrupt binding or stale generation denies affected activation and reports the reason. |
| Persistence | M5 | Close UI, restart controller, reboot, reconnect and update driver. Confirm verified recovery or explicit bypass with no migration to another device. |
| DSP | M1/M4 | At 44.1, 48 and 96 kHz offline and at advertised rates on hardware, compare against an independent reference within 0.1 dB over the recorded passband. Verify HSC Q, channel isolation, finite output, unity bypass and Protected trim. Record capture location and exclude double EQ. |
| Performance | M6 | On target PC measure p99 below 1 ms per 480-frame stereo block at 48 kHz. Record CPU, RAM, latency and callback audit for allocation, blocking and extra block buffering. |
| Reliability | M6 | Log two hours of playback with rapid saves, invalid files, suspend/resume, unplug and concurrent outputs. Investigate attributable crashes or unexpected glitches before release. |
| Rollback | M3/M6 | Compare preinstall inventory with post-uninstall and post-upgrade results. Restore original OEM settings on previously selected endpoints, preserve user TXT and leave unrelated drivers intact. |

Release evidence also includes Windows CI results for Cargo format, Clippy, tests and release build, ABI/export checks and WDK package/catalog/signature verification. Keep private signing keys out of the repository.

### Recovery walkthroughs

| Event | Audio state | What the user sees | Evidence to retain |
|---|---|---|---|
| Invalid TXT save | The verified output keeps its last accepted bank. On first use with no valid bank, it stays bypassed. | File and line error, reason and last accepted generation. Fixing the file allows the next valid commit. | Invalid input, parser diagnostic and unchanged generation, then the single successful commit after correction. |
| Switch fails while A and B play | A continues if preflight fails. After revocation starts, B stays disabled until A is proven inactive and restored. An unacknowledged A has unknown state. After confirmed detach and failed B attach, stay bypassed pending rollback. | Show the failed step and last verified endpoint. Display “Recovery required” for uncertain state. | Journal, generations, per-instance acknowledgments or teardown evidence, inventories and synchronized A/B captures. |
| No scoped route for the target | The probe makes no changes. An existing verified output continues, or the app stays unbound on first use. Offline preview remains available. | Target marked unsupported with driver-specific reason. Live support remains unverified. | Driver version, observed scope, candidate route, missing prerequisite and baseline inventory. |

## Engineering references

Consult these when validating the candidate implementation and packaging route. Driver support remains a hardware-trial result.

- [Endpoint ID](https://learn.microsoft.com/en-us/windows/win32/api/mmdeviceapi/nf-mmdeviceapi-immdevice-getid) and [stable identity property](https://learn.microsoft.com/en-us/windows/win32/coreaudio/pkey-audioendpoint-stableid)
- [APO initialization v2](https://learn.microsoft.com/en-us/windows/win32/api/audioenginebaseapo/ns-audioenginebaseapo-apoinitsystemeffects2) and [v3](https://learn.microsoft.com/en-us/windows/win32/api/audioengineextensionapo/ns-audioengineextensionapo-apoinitsystemeffects3)
- [APO architecture](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/audio-processing-object-architecture), [implementation](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/implementing-audio-processing-objects), [Windows 11 APIs](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/windows-11-apis-for-audio-processing-objects) and [deployment](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/deploying-audio-processing-objects)
- [Rust for Windows](https://github.com/microsoft/windows-rs), [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html) and [SYSVAD reference sample](https://github.com/microsoft/Windows-driver-samples/tree/main/audio/sysvad)
