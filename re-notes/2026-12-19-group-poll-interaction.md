# Group poll detail and vote

The baseline 0.3.10 preview renders a `group.poll` notification but does not call its detail helper or expose an option action. The local implementation follows the public zca-js API declarations and source pinned to `7d514b9c1b761521d5763a391858efe64b291430`.

- [Detail source](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/getPollDetail.ts) uses `POST /api/poll/detail` with form `params`, containing `poll_id` and `imei`. This corrects the unused GET helper in the baseline.
- [Vote source](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/votePoll.ts) uses `GET /api/poll/vote` with query `params`, containing `poll_id`, `option_ids`, and `imei`. The array is the complete choice set and can be empty to withdraw. Use a single request with no automatic retry.
- [Models](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/models/Board.ts) supply `closed`, `allow_multi_choices`, `num_vote` and authoritative `option_id` / `voted` fields. The vote response contains updated options. Treat a missing option ID as display-only.

ZaLite reuses its existing Session request path and group host checks. Tests use synthetic poll IDs and values. Endpoint compatibility with the owner's authenticated account and the group-specific permissions remain to be verified in an isolated test group.
