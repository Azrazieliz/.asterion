# .asterion

[![Core conformance](https://github.com/Azrazieliz/.asterion/actions/workflows/conformance.yml/badge.svg?branch=main)](https://github.com/Azrazieliz/.asterion/actions/workflows/conformance.yml)
[Format](spec/FORMAT.md) · [Language](spec/LANGUAGE.md) · [JavaScript](reference/runtime.mjs) · [Python SDK](sdk/python/README.md) · [Applications](#applications) · [License scope](LICENSE.md)

**Store data and the operations that use it in separate files. Pin their versions, run them offline and inspect how a result was produced.**

A calculation can change when someone replaces its input file. Asterion lets the author declare exactly which version an operation depends on. A reader can inspect those dependencies before execution. A successful run returns a receipt with the inputs, result, seed, dependency identifiers and execution trace.

## Why Asterion matters to the open-source ecosystem

**How can a maintainer tell whether a new reader, a format migration or a dependency update changed a computation?** Asterion gives projects a shared way to answer that question. A maintainer can publish a small set of packages, the operation to run and the expected result. Another developer can reproduce the issue offline without the original application or access to its services.

- **Build a compatible tool.** The [binary format](spec/FORMAT.md) and [expression language](spec/LANGUAGE.md) describe what to implement. The [JavaScript runtime](reference/runtime.mjs) and [Python SDK](sdk/python/README.md) give developers working code they can embed, inspect and adapt under the [MIT license](LICENSE.md).
- **Catch a change in behavior.** Our [interoperability test](sdk/python/tests/test_interop.py) migrates four packages from a binary container to indexed SQLite snapshots, then compares every coordinate, color and area across 21 frames in JavaScript and Python. A new implementation can use the [same public fixtures](examples/KINETIC.md) as a compatibility target.
- **Trace a regression.** The runtime rejects a replacement package when its digest differs from the declared dependency. Execution receipts record which versions ran, so maintainers can compare two runs and isolate what changed.

The [four first-party integrations](#applications) show where these problems arise in practice. For example, the public Python SDK shares its storage, evaluation, type checking, migration and component code with [Asterion Nexus](https://github.com/Azrazieliz/AsterionNexus/tree/551974c525f3359d2decdac3d4bd2fd06e0e6929/vendor/asterion-format/asterion). Independent projects can reuse those five modules and the tests without adopting Nexus or its proprietary Executables.

## Try it in a minute

Use Node.js 20+ in a POSIX shell. The JavaScript example has no npm dependencies.

```sh
git clone --depth 1 --branch main https://github.com/Azrazieliz/.asterion.git asterion-format
cd asterion-format
node examples/demo.mjs
```

The [demo](examples/demo.mjs) writes two files under `examples/generated/`. The Knowledge package `Concept.astk` holds a scale of **3**. The operator `Executor/scale` reads that value and multiplies it by **7**. Look for `"result": 21` in the receipt.

Change the input without changing either file.

```sh
node reference/cli.mjs verify examples/generated/Concept.astk
node reference/cli.mjs run examples/generated/Executor.asterion Executor/scale '{"x":9}' examples/generated/Concept.astk
```

The result is **27**. Omit the final path to see `E_DEP`. Supply `{"x":0}` with both files to see the operator reject a failed precondition with `E_CONSTRAINT`. A different Knowledge file with the same ID and a different digest also fails the dependency check.

## One computation, two runtimes

The [kinetic aperture](examples/KINETIC.md) uses four files. One defines geometry, one calculates the phase, one supplies colors and one assembles the frame. Open the browser viewer to inspect the polygons, or use the same files in a headless client.

| | JavaScript reference | Python SDK |
| --- | --- | --- |
| Storage | v0.1 binary header, canonical JSON index and byte blocks | v0.2 indexed SQLite snapshots with chunked resources |
| Identity | Digest of the whole package | Revision digest within a package |
| Reading | Inspect a manifest and verify individual blocks or the whole package | Read by revision, stream byte ranges and inspect embedded packages |
| Writing | Pack a new binary | Commit against an expected head, branch or restore an ancestor |
| Execution | [Bounded expressions](spec/LANGUAGE.md) in Node.js or a browser | [Read-only sessions](sdk/python/README.md#integrate-a-read-only-session) and a lower-level evaluator |

To compare them, run the following from the repository root with Python 3.11+ and Node.js installed. These checks use the source checkout directly.

```sh
node reference/conformance.mjs
node examples/kinetic-test.mjs
PYTHONPATH=sdk/python python3 -m unittest discover -s sdk/python/tests -v
```

The Python test migrates the four files, opens the indexed graph and compares **all 21 frame results** against JavaScript, including coordinates, colors and areas. Frame 10 has a radius of 60. The two formats use different identifiers and receipt structures, so the test compares the computed values. This fixture establishes compatibility for the operations it exercises.

### Use the SDK in an application

The [installation and migration guide](sdk/python/README.md) includes a complete example of creating a versioned package. To try the session API directly, run this from the same checkout.

```sh
PYTHONPATH=sdk/python python3 - <<'PY'
from pathlib import Path
from tempfile import TemporaryDirectory
from asterion_format import Session, migrate

with TemporaryDirectory() as output:
    root = Path(output)
    migrate(Path("examples/kinetic").glob("*"), root)
    with Session.open(root / "Aperture.asterion", root / "Motion.astk",
                      root / "Mechanism.astk") as session:
        receipt = session.request({"method": "run", "params": {
            "entry": "Aperture/frame", "inputs": {"tick": 10}
        }})
        print(receipt["result"]["radius"])           # 60
        print(sorted(receipt["dependencies"]))       # Aperture, Mechanism, Motion, Palette
PY
```

The palette is embedded during migration. The session opens the remaining packages read-only. Digests identify content. Applications must still decide which publishers and inputs to trust.

## Applications

Four projects maintained by [Azrazieliz](https://github.com/Azrazieliz) use Asterion technology at different layers. The links below point to specific source revisions. These are first-party integrations. Product features belong to their respective applications, and some use native extensions beyond the two public runtimes.

### Asterion Control · from requirements to Android source

Control can turn supported natural-language requirements into a reviewed description of records, references, constraints and operations. Its [contract compiler](https://github.com/Azrazieliz/Asterion-Comander/blob/708c6608f2e110dfe70313e1b1c5c62335b2ff96/native/control-intelligence/src/cognition/engineering/system_contract.rs) extracts typed clauses. The [workflow implementation](https://github.com/Azrazieliz/Asterion-Comander/blob/708c6608f2e110dfe70313e1b1c5c62335b2ff96/native/control-intelligence/src/cognition/engineering/system_workflows.rs) groups changes across records so a failed operation can roll back. The [source generator](https://github.com/Azrazieliz/Asterion-Comander/blob/708c6608f2e110dfe70313e1b1c5c62335b2ff96/native/control-intelligence/src/cognition/engineering/system_source.rs) builds Java and Android components in isolation.

**A measured example.** The [December 23 assessment][control-report] records a generated 14-file system, seven scenarios, 1,202 host checks and 217 durable reopens. It reports successful Android bytecode compilation and unsigned APK assembly. The scenarios came from the reviewed requirements. The assessment did not run the APK on a phone or establish general engineering competence.

Control also links imports and bindings across [repository snapshots](https://github.com/Azrazieliz/Asterion-Comander/blob/4366f4c1f2e31cea5271847d3a105f74090518a7/native/control-intelligence/src/cognition/engineering/repository.rs), proposes [source edits](https://github.com/Azrazieliz/Asterion-Comander/blob/4366f4c1f2e31cea5271847d3a105f74090518a7/native/control-intelligence/src/cognition/engineering/edit.rs) and can [resume computation](https://github.com/Azrazieliz/Asterion-Comander/blob/4366f4c1f2e31cea5271847d3a105f74090518a7/native/control-intelligence/src/cognition/continuation.rs). Its [integration manifest](https://github.com/Azrazieliz/Asterion-Comander/blob/4366f4c1f2e31cea5271847d3a105f74090518a7/native/control-intelligence/wp09-integration.json) identifies the shared runtime revision and local changes. [Planning](https://github.com/Azrazieliz/Asterion-Comander/blob/4366f4c1f2e31cea5271847d3a105f74090518a7/native/control-intelligence/src/cognition/planning.rs) and [authorized device operations](https://github.com/Azrazieliz/Asterion-Comander/blob/4366f4c1f2e31cea5271847d3a105f74090518a7/asterion_remote/phone_bridge.py) have separate responsibilities. Producing a plan does not authorize an action.

### Asterion Nexus · Android packages, Knowledge and saved work

Nexus distinguishes [legacy, indexed and neutral containers](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusAsterionPackage.kt) during import. Its [shelf](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusAsterionShelf.kt) browses Knowledge, originals and operations. Users can select compatible [Knowledge files](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusKnowledgeFiles.kt) for an Executable, run the corresponding workflow and return to [saved results](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusExecutableResultsActivity.kt). The [result store](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusIntegratedResults.kt) retains generated content and its associated records.

The [nine product roles](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusExecutableStream.kt) are separate from the open runtime. The [acquisition routes](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusFullAcquisition.kt) and [training controls](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusExecutableTraining.kt) distinguish these areas of work.

| Roles | Product workflows |
| --- | --- |
| E01 · E02 | Drawing, image editing and realistic image construction |
| E03 · E04 | Geometry, surface reconstruction, animation and motion |
| E05 · E06 | Sound, audio continuity, vocal identity and singing alignment |
| E07 · E08 | Writing and visual identification |
| E09 | Knowledge creation with a [separate signed task path](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/nexus/NexusSignedCreatorTask.kt) |

Supporting code covers [persistent download jobs and retries](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/app/src/main/java/com/asterion/videoflow/NexusDirectAcquisitionWorker.kt), [TeraBox browsing and file operations](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/fusion/src/main/java/com/ailm/android/runtime/TeraBoxIntegration.kt) and [pause and stop handling](https://github.com/Azrazieliz/AsterionNexus/blob/551974c525f3359d2decdac3d4bd2fd06e0e6929/fusion/src/main/java/com/ailm/android/runtime/AutomationRunController.kt). These are implementation references. They do not establish device reliability, successful training or output quality for every role.

### NoWorld: False Horizon · content intake and persistent simulation

The Unreal project uses an [Asterion content adapter](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Scripts/production/asterion_content_intake.py) to check source identities, stage candidate artifacts and write a receipt. A receipt records what was staged. The game retains authority over acceptance and installation.

The game implements the following systems in its own Unreal code.

- **Territory and government.** [Territorial control](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGTerritoryControlExecution.cpp), [sovereignty](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGSovereigntyExecution.cpp), [Domain Cores](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGDomainCoreExecution.cpp) and [civilization development](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGCivilizationDevelopment.cpp).
- **Operations.** [Armies and warfare](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGMilitaryExecution.cpp), [logistics](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGLogisticsExecution.cpp), [mission reservations](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGDispatchMissionExecution.cpp) and [exploration](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGWorldExplorationService.cpp).
- **Individuals and events.** [Individual decisions](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGIndividualAutonomyService.cpp), [knowledge and beliefs](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGCharacterKnowledgeExecution.cpp), [combat triggers](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/Combat/OGCombatTriggerRuntime.cpp) and [scheduled world events](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/World/OGWorldDirectorExecution.cpp). The [living-world runtime](https://github.com/Azrazieliz/NoWorld-False-Horizon/blob/d1388c8a3626e8ada45068b05bca7df6beee3506/Source/OfflineGame/Private/Runtime/OGWorldLivingExecution.cpp) routes recorded outcomes into character and narrative systems.

### Asterion Games · gameplay and Codex in one Android application

Games stores [server-specific game knowledge](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/ComputationalCodex.kt) and distinguishes source material, hypotheses, observations and simulation results. Its [NoWorld adapter](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/NoWorldSource.kt) checks a pinned program digest before invoking an operation with the selected perspective.

- **Observe and act.** [Live frames and text recognition](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/LiveVisionService.kt) supply observations. The [Android accessibility service](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/GameAccessibilityService.kt) checks foreground state and dispatches gestures. The [decision loop](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/Brain.kt) uses scene cues and recorded outcomes, then looks for evidence of the result.
- **Plan.** [Dailies, Farm and Events](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/Objectives.kt) track account inventory, time windows and completion evidence. The [route planner](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/RoutePlanner.kt) ranks known paths to a goal.
- **Compare strategies.** The [battle simulator](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/BattleLab.kt) models damage, healing, shields, resource changes and stacking rules. [Lineup comparisons](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/TeamEffects.kt) reuse paired scenarios. The [advisor](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/CodexStrategyAdvisor.kt) withholds unsupported rankings.
- **Track releases.** [Official website and X readers](https://github.com/Azrazieliz/Asterion-Games/blob/791c38b4f9b0eb61357ceed5ccf6ee7664778d77/app/src/main/java/com/gamepilot/OfficialAcquisition.kt) collect announcements and identify possible characters and events. A mention starts an unconfirmed record. Source access, credentials and game-specific coverage affect what can be detected.

## Conformance and contributions

The [workflow](.github/workflows/conformance.yml) checks core behavior, binary fixtures, the installed Python SDK, cross-runtime replay and the license inventory. A useful bug report gives another implementer enough information to reproduce a difference.

1. [Open an issue](https://github.com/Azrazieliz/.asterion/issues/new) with the format version, commit, runtime and operating system.
2. Include a small synthetic package or a script that constructs it. Remove credentials, private data and production assets.
3. Give the expected value, actual receipt or error code, and the relevant [format](spec/FORMAT.md) or [language](spec/LANGUAGE.md) rule.
4. For a fix, add a regression case. For a wire-format change, explain how existing readers and stored packages behave.

## Licensing

The [MIT grant](LICENSE.md) covers the listed specifications, shared JavaScript and Python code, developer tools, conformance tests, examples and four identified binary fixtures. Include the [license text](LICENSES/MIT.txt) when redistributing covered material.

**E01–E09 and specialized intelligence remain proprietary.** The license does not extend to linked application repositories, product models or Knowledge collections. The [architecture roadmap](spec/ARCHITECTURE.md) describes the broader project.

[control-report]: https://github.com/Azrazieliz/Asterion-Comander/blob/708c6608f2e110dfe70313e1b1c5c62335b2ff96/docs/control-system-cross-entity-assessment-20261223.json
