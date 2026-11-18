# Auth

`AUTH_MODE` selects how browser users are identified. API tokens work in
every mode.

| Mode | Who you are |
|---|---|
| `none` (default) | The built-in local user. Owns the `Default` project; can create more. |
| `clerk` | A Clerk user. First sign-in creates the user and a first project. |

## Enabling Clerk (later)

1. Create a Clerk application.
2. Set:
   ```
   AUTH_MODE=clerk
   CLERK_PUBLISHABLE_KEY=pk_live_...
   CLERK_JWT_PUBLIC_KEY="-----BEGIN PUBLIC KEY-----\n...\n-----END PUBLIC KEY-----"
   CLERK_AUTHORIZED_PARTIES=https://atp.example.com
   ```
   The public key is under Clerk Dashboard > API keys > *JWT public key*.
   Sessions are verified locally (RS256), no call to Clerk per request.
3. Restart. Signed-out visitors are sent to `/sign-in`; `/v1` answers 401
   without a token or Clerk session.

The other app can also send its Clerk session JWT as the bearer (with
`X-Project-Id` to choose a project) if both apps share a Clerk instance.

Status: implemented and compiled, not yet exercised against a live Clerk
instance. Test with a development instance before switching production.
