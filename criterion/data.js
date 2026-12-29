window.BENCHMARK_DATA = {
  "lastUpdate": 1798534963831,
  "repoUrl": "https://github.com/kani-app/kani",
  "entries": {
    "Benchmark": [
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "a1448d0fae1fe818161833a52effebb998b59ec0",
          "message": "ci: share one rust cache, drop the fat-LTO bench build, gate bench regressions (#3)\n\n* ci: share one rust cache, drop the fat-LTO bench build, gate bench regressions\n\n* docs: apply COMMENT_STYLE.md to the CI change",
          "timestamp": "2026-08-06T08:02:24Z",
          "url": "https://github.com/ArloB/kani/commit/a1448d0fae1fe818161833a52effebb998b59ec0"
        },
        "date": 1786026586382,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3585107,
            "range": "± 9224",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1176676,
            "range": "± 21778",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "d46c8093f1d6415a6485aec566f9d9f93cc4ecae",
          "message": "Feature/stage 4 tiering (#4)\n\n* feat: publish a compatibility tier for every REST operation and CLI command\n\n* feat: promote OPDS and the recovery commands to the stable tier\n\n* fix: rollback verifies a backup, it does not roll one back\n\n* refactor: rename kani-cli rollback to backup-verify\n\n* docs: add the Stage 4 stability statements and report the schema version\n\n* feat: emit API token timestamps as RFC 3339\n\n* chore: remove EXAMPLE_EXTENSION.yaml and correct the built-in sources claim\n\n* chore: stop naming individual extensions across the repo\n\n* fix: resolve client IP through one trusted-proxy aware path\n\n* feat: accept WASM metadata flags when publishing\n\n* feat: expand source compatibility and image transforms\n\n* style: apply repository formatting\n\n* Changed to a single version docs flow",
          "timestamp": "2026-08-07T14:18:44Z",
          "url": "https://github.com/ArloB/kani/commit/d46c8093f1d6415a6485aec566f9d9f93cc4ecae"
        },
        "date": 1786942453384,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3621212,
            "range": "± 226139",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1199736,
            "range": "± 10552",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "d46c8093f1d6415a6485aec566f9d9f93cc4ecae",
          "message": "Feature/stage 4 tiering (#4)\n\n* feat: publish a compatibility tier for every REST operation and CLI command\n\n* feat: promote OPDS and the recovery commands to the stable tier\n\n* fix: rollback verifies a backup, it does not roll one back\n\n* refactor: rename kani-cli rollback to backup-verify\n\n* docs: add the Stage 4 stability statements and report the schema version\n\n* feat: emit API token timestamps as RFC 3339\n\n* chore: remove EXAMPLE_EXTENSION.yaml and correct the built-in sources claim\n\n* chore: stop naming individual extensions across the repo\n\n* fix: resolve client IP through one trusted-proxy aware path\n\n* feat: accept WASM metadata flags when publishing\n\n* feat: expand source compatibility and image transforms\n\n* style: apply repository formatting\n\n* Changed to a single version docs flow",
          "timestamp": "2026-08-07T14:18:44Z",
          "url": "https://github.com/ArloB/kani/commit/d46c8093f1d6415a6485aec566f9d9f93cc4ecae"
        },
        "date": 1787547428719,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3698762,
            "range": "± 323032",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1196519,
            "range": "± 22619",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "d46c8093f1d6415a6485aec566f9d9f93cc4ecae",
          "message": "Feature/stage 4 tiering (#4)\n\n* feat: publish a compatibility tier for every REST operation and CLI command\n\n* feat: promote OPDS and the recovery commands to the stable tier\n\n* fix: rollback verifies a backup, it does not roll one back\n\n* refactor: rename kani-cli rollback to backup-verify\n\n* docs: add the Stage 4 stability statements and report the schema version\n\n* feat: emit API token timestamps as RFC 3339\n\n* chore: remove EXAMPLE_EXTENSION.yaml and correct the built-in sources claim\n\n* chore: stop naming individual extensions across the repo\n\n* fix: resolve client IP through one trusted-proxy aware path\n\n* feat: accept WASM metadata flags when publishing\n\n* feat: expand source compatibility and image transforms\n\n* style: apply repository formatting\n\n* Changed to a single version docs flow",
          "timestamp": "2026-08-07T14:18:44Z",
          "url": "https://github.com/ArloB/kani/commit/d46c8093f1d6415a6485aec566f9d9f93cc4ecae"
        },
        "date": 1788173325560,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3712425,
            "range": "± 9733",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1209730,
            "range": "± 36713",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "df66fb2fcd24f333d1719211a008732abb9c9c2b",
          "message": "v1.0.0-rc.1 (#18)\n\n* Improved CSP hash mechanism + added missing vendor error\n\n* Changes to DSL parser to avoid overflows during parsing\n\n* Started work on browser_shim improvements\n\n* Improve DSL arena safety and browser challenge resilience\n\n* Added missing auto_scroll field to test fixtures\n\n* Capture browser payloads in the solver, with capability probing and auth\n\n* Retire the local Puppeteer browser and the capture_url_param ABI\n\n* Gate browser_payload on the live solver at install time\n\n* Name the missing capability instead of referring back to it\n\n* Warn when solver traffic would cross a routable network in the clear\n\n* Map source failures to statuses the caller can act on\n\n* Fix two tests that failed only under parallel load\n\n* Let an admin test the solver URL before saving it\n\n* Detect duplicates by page identity, not archive bytes\n\n* Retire the browser env vars, counters, and diagnostics\n\n* Record that two browser settings no longer govern anything\n\n* Stop offering two browser settings that do nothing\n\n* Drop the browser from the image and document the solver\n\n* Reuse one HTTP client for solver calls\n\n* Refresh the sqlx cache against the migrated schema\n\n* Add the detectors the waste sweep needs\n\n* Rebaseline the i18n orphan list against the pre-1.0 branch\n\n* Teach the dead-JS scanner about dynamic-import member access\n\n* Close the five escalations from the waste-sweep triage\n\n* Make endpoint tests assert what the handler produced\n\n* Replace 98 per-route auth tests with one route-driven harness\n\n* Consolidate the repetitive half of the REST test suite\n\n* Fold four families of near-identical tests into tables\n\n* Make two rejection tests assert why they were rejected\n\n* Make 31 WASM tests actually run, and fix weak assertions outside kani-web\n\n* Stop the chapter-list stream bridge losing items to a partial write\n\n* Tighten the remaining crates' rejection and filter tests\n\n* Verify covers reach the library, not just the manga row\n\n* Delete the dead frontend the detectors identified\n\n* Verify JS by bundling rather than node --check\n\n* Rename the browser settings for the worker they actually configure\n\n* Consolidate 113 migrations into one baseline\n\n* Fail the squash generator on rows it would drop\n\n* Constrain host-side HTML pagination\n\n* Remove unused dependencies and dead Rust, rename the V8 reaper\n\n* Keep the stub metadata provider out of release builds\n\n* Match the HAR entry to the endpoint under test\n\n* Share one artifact signing implementation\n\n* Share the evaluator field and id helpers\n\n* Share the codegen option emitter\n\n* Fix two lint failures the verification had been hiding\n\n* Narrow 383 pub items to the visibility they actually need\n\n* Wire the two unfinished features, delete the six dead items\n\n* Drain redundant_pub_crate by narrowing, not widening\n\n* Collapse the duplicate Codecov config and drop dead config\n\n* Clear the bundle output directory before each build\n\n* Walk the operator through solver setup\n\n* Add the support-bundle and extension-authoring quickstart docs\n\n* Bump workspace version to 1.0.0-rc.1\n\n* Removed multiple-blank-lines issue from support-bundle.md\n\n* modified:   docs/docs/admin/support-bundle.md\n\n* Fixed clippy error\n\n* Restore .github/workflows/fragments/build-setup.yml\n\n* Record the build-setup.yml false-dead-code finding in the constraints register",
          "timestamp": "2026-09-02T15:02:27Z",
          "url": "https://github.com/ArloB/kani/commit/df66fb2fcd24f333d1719211a008732abb9c9c2b"
        },
        "date": 1788772551517,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3653829,
            "range": "± 44588",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1190816,
            "range": "± 83642",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "2b3372ca5a99e84be15d70e854bca9b58c5e43da",
          "message": "Merge pull request #21 from ArloB/release/1.0.0-rc.3\n\nRelease/1.0.0 rc.3",
          "timestamp": "2026-09-14T07:11:30Z",
          "url": "https://github.com/ArloB/kani/commit/2b3372ca5a99e84be15d70e854bca9b58c5e43da"
        },
        "date": 1789379306811,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 2847538,
            "range": "± 6448",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 914295,
            "range": "± 2222",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "9045c8482fdf15e80c8e2e6f6a8e309544054f49",
          "message": "Ci/release setup dist profile (#22)\n\nImproved the release pipeline by reducing build time",
          "timestamp": "2026-09-14T14:49:14Z",
          "url": "https://github.com/ArloB/kani/commit/9045c8482fdf15e80c8e2e6f6a8e309544054f49"
        },
        "date": 1789984529216,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3691988,
            "range": "± 98237",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1242720,
            "range": "± 19681",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "4b1cb5e141b5c6151c74ac66790dca964bbe7e31",
          "message": "Add kani-cli check, sharing the server's install checks (#38)\n\n* Add kani-cli check, sharing the server's install checks\n* Report undeclared cache namespaces in kani-cli check\n* Make the hooks fixture use the real cache API, and keep fixtures valid\n* Refuse unknown keys in YAML extensions\n* Never run a source with its scripts silently dropped",
          "timestamp": "2026-09-26T04:25:23Z",
          "url": "https://github.com/kani-app/kani/commit/4b1cb5e141b5c6151c74ac66790dca964bbe7e31"
        },
        "date": 1790592769728,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3730409,
            "range": "± 13372",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1215283,
            "range": "± 17082",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "74c05ff578a149f543e2c1d84e814c575249ba36",
          "message": "Mark a chapter read when the reader pages past its end (#58)",
          "timestamp": "2026-09-30T13:57:53Z",
          "url": "https://github.com/kani-app/kani/commit/74c05ff578a149f543e2c1d84e814c575249ba36"
        },
        "date": 1791199581970,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3718942,
            "range": "± 260904",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1207834,
            "range": "± 18901",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "74c05ff578a149f543e2c1d84e814c575249ba36",
          "message": "Mark a chapter read when the reader pages past its end (#58)",
          "timestamp": "2026-09-30T13:57:53Z",
          "url": "https://github.com/kani-app/kani/commit/74c05ff578a149f543e2c1d84e814c575249ba36"
        },
        "date": 1792403547930,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3673028,
            "range": "± 89851",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1194662,
            "range": "± 10327",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "15a769959d979bb25e6f7129904988de5f723f86",
          "message": "Merge pull request #66 from kani-app/main\n\nRelease 1.0.0 (#64)",
          "timestamp": "2026-10-22T07:07:35Z",
          "url": "https://github.com/kani-app/kani/commit/15a769959d979bb25e6f7129904988de5f723f86"
        },
        "date": 1793009060448,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3328626,
            "range": "± 44796",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1267983,
            "range": "± 22605",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "15a769959d979bb25e6f7129904988de5f723f86",
          "message": "Merge pull request #66 from kani-app/main\n\nRelease 1.0.0 (#64)",
          "timestamp": "2026-10-22T07:07:35Z",
          "url": "https://github.com/kani-app/kani/commit/15a769959d979bb25e6f7129904988de5f723f86"
        },
        "date": 1794832759238,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 2442698,
            "range": "± 75008",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 840483,
            "range": "± 2209",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "Arlo Burke",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "GitHub",
            "username": "web-flow",
            "email": "noreply@github.com"
          },
          "id": "15a769959d979bb25e6f7129904988de5f723f86",
          "message": "Merge pull request #66 from kani-app/main\n\nRelease 1.0.0 (#64)",
          "timestamp": "2026-10-22T07:07:35Z",
          "url": "https://github.com/kani-app/kani/commit/15a769959d979bb25e6f7129904988de5f723f86"
        },
        "date": 1796051356020,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 2489094,
            "range": "± 57844",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 860435,
            "range": "± 3141",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "ArloB",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "ArloB",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "id": "957ab08de0510f0f57bbd19823a1d705be5d4148",
          "message": "Improved documentation",
          "timestamp": "2026-12-11T10:41:23Z",
          "url": "https://github.com/kani-app/kani/commit/957ab08de0510f0f57bbd19823a1d705be5d4148"
        },
        "date": 1797281013485,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 3345783,
            "range": "± 50132",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 1038680,
            "range": "± 16209",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "ArloB",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "ArloB",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "id": "957ab08de0510f0f57bbd19823a1d705be5d4148",
          "message": "Improved documentation",
          "timestamp": "2026-12-11T10:41:23Z",
          "url": "https://github.com/kani-app/kani/commit/957ab08de0510f0f57bbd19823a1d705be5d4148"
        },
        "date": 1798462788998,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 2059775,
            "range": "± 23702",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 741790,
            "range": "± 23101",
            "unit": "ns/iter"
          }
        ]
      },
      {
        "commit": {
          "author": {
            "name": "ArloB",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "committer": {
            "name": "ArloB",
            "username": "ArloB",
            "email": "arlo.burke2@gmail.com"
          },
          "id": "3fee5f5a7fbe9d81e1dcbe390843857965e8aad6",
          "message": "fix: stop imports waiting for covers and repair two CI workflows\n\nImporting a backup downloaded each cover before moving to the next series,\nwaiting up to 30 seconds for every one it could not fetch. Leave covers to\nthe existing background task. This also removes about 39% of the test time\nin CI, where 17 import tests waited 60 seconds each.\n\nRefresh the CI cache daily, so a quiet week no longer leaves every pull\nrequest building from nothing.\n\nRemove the criterion folders that rust-cache restores without their files.\nThey made criterion print an error into its results, which failed every\nbenchmark run that restored a cache. Raise the slowdown alert to 200%,\nbecause shared runners vary by more than the old margin allows.\n\nKANI-119\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\nClaude-Session: https://claude.ai/code/session_01Htf8Ke4SLbDw9XnLbBqj9W",
          "timestamp": "2026-12-29T08:59:16Z",
          "url": "https://github.com/kani-app/kani/commit/3fee5f5a7fbe9d81e1dcbe390843857965e8aad6"
        },
        "date": 1798534963255,
        "tool": "cargo",
        "benches": [
          {
            "name": "blueprint_eval/html_200_rows",
            "value": 2651561,
            "range": "± 82035",
            "unit": "ns/iter"
          },
          {
            "name": "blueprint_eval/json_200_rows",
            "value": 782065,
            "range": "± 4596",
            "unit": "ns/iter"
          }
        ]
      }
    ]
  }
}