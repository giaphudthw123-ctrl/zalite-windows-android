# Native contact card

Sources at zca-js commit `7d514b9c1b761521d5763a391858efe64b291430`:

- [getQR.ts](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/getQR.ts) posts encrypted `fids` to the friend service `/api/friend/mget-qr`.
- [sendCard.ts](https://github.com/RFS-ADRENO/zca-js/blob/7d514b9c1b761521d5763a391858efe64b291430/src/apis/sendCard.ts) posts an encrypted type 6 message to the file service. The `msgInfo` field is stringified JSON with `contactUid` and `qrCodeUrl`. Direct and group payload routing differ. Zalite omits the optional phone field.

Verification uses synthetic payloads. Reconciliation uses the server message ID and the request client ID. A live account has not been used.
