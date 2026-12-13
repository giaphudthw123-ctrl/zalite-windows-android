# Self-profile read/update contract — 2026-12-13

Public source evidence only. No live account request or private capture was used.

## Sources

- zca-js2.4.0, MIT, commit
  `7d514b9c1b761521d5763a391858efe64b291430`:
  [LICENSE](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/LICENSE),
  [fetchAccountInfo](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/fetchAccountInfo.ts),
  [updateProfile](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/updateProfile.ts),
  [getBizAccount](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/getBizAccount.ts),
  [User model](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/models/User.ts),
  [gender enum](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/models/Enum.ts).
- Zalux `83b1996f7a3699a3e9664b32746b557fda127ca0`,
  `crates/zalo-app/src/chat.rs` `update_own_profile` corroborates the route and
  payload. It is GPL; its implementation was not copied. In particular, its
  fabricated DOB fallback and unconditional empty Business object are not used.
- Existing Zalite `Session::sync_profile_me` already reads `me-v2`; the new
  module uses the existing encrypted Session and allowlisted endpoint machinery.

## Confirmed source-level wire shape

1. GET profile endpoint `/api/social/profile/me-v2`; data has `profile` with
   `userId`, `displayName`/`zaloName`, `sdob` and gender. Numeric `dob` is not
   assigned invented epoch units. Readable DOB uses an actual `sdob` date.
2. POST `/api/social/friend/get-bizacc`; encrypted params `{fid: own_uid}`.
   Documented response data includes numeric `pkgId` and optional `biz` with
   `desc`, `cate`, `addr`, `website`, `email`. Unknown fields inside `biz` must
   survive unchanged. `pkgId` has no verified personal/business classification.
3. POST `/api/social/profile/update`; encrypted params contain:
   - `profile`: JSON **string**, `{name, dob: YYYY-MM-DD, gender: 0|1}`.
   - `biz`: JSON **string** preserving the current Business object.
   - `language`: `vi`.
   zca-js documents response data as an empty string. A successful HTTP status,
   malformed envelope or Session's generic null keepalive is not a profile ACK.

zca-js explicitly warns that omitting `biz.cate` removes a Business account's
category. The application therefore reads Business preservation data before any
write and does not blindly send `{}` when the read fails.

## Conservative boundaries and uncertainty

- The `me-v2` and Business read share a 25-second total deadline. A Business error
  retains the self-profile view with saving disabled and a reload explanation.
- Missing `biz`, missing/non-numeric `pkgId`, nonzero/malformed envelopes and
  nonempty Business objects without integer category remain Unknown. The module
  treats explicit `biz:null`/empty object in the documented successful shape as
  verified absent. A personal account whose response omits `biz` stays blocked
  until observed-schema evidence can justify a more permissive interpretation.
- Names are nonblank Unicode without an invented server whitelist. Calendar
  validation accepts Vietnamese or ISO dates, rejects impossible/future dates,
  requires explicit gender and never supplies `1970`/`1990` as a missing DOB.
- Save uses the active owner's snapshot and one `Session::post_form` attempt,
  with a 20-second deadline. No transport failover/retry replays an uncertain
  write. Only code0 with an actual non-null acknowledgement is accepted.
- Worker/UI must ignore stale owner/request results and preserve drafts on
  errors. If the write ACK succeeds but a later read fails, show saved-but-not-
  refreshed rather than automatically resending or reporting the write failed.
- Real profile names remain server-governed. A local display alias is separate
  and cannot be advertised as bypassing Zalo's server validation or limits.

## Verification

Fixtures use synthetic identities and data only: nested JSON-string payloads,
unknown Business field preservation, missing Business blocking, calendar and
gender validation, strict envelope/owner checks, and pre-network write refusal.
No real login, profile change, Business account or server name-limit acceptance
has been exercised by this source-level implementation.
