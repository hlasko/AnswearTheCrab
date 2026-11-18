# Using this backend from another app

One instance serves many projects. Another app's UI talks to `/v1` with a
project token; the workers (harvest, briefs, drafts) do the work.

## 1. Get a token

In this app: **Project settings & API** (sidebar) > *Create token*. Copy the
`atp_...` secret; it is shown once. A token acts in one project only.

## 2. Allow the other app's origin (browser calls only)

```
API_CORS_ORIGINS=https://app.example.com,http://localhost:5173
```

Server-to-server calls need no CORS. Prefer calling from the other app's
backend so the token never reaches a browser.

## 3. Call it

```bash
T=atp_...
curl -X POST localhost:3000/v1/searches -H "Authorization: Bearer $T" \
  -H 'content-type: application/json' \
  -d '{"keyword":"pompa ciepła","market":"pl-pl","light":true}'
# 202 {"id":"…","status":"pending","poll":"/v1/searches/…"}

curl localhost:3000/v1/searches/<id> -H "Authorization: Bearer $T"
# {"search":{"status":"done",…},"suggestions":[…],"light":{"paa":[…]}}
```

Briefs: `POST /v1/briefs {"topics":["…"],"market":"pl-pl"}` then
`GET /v1/briefs/{id}`. Drafts: `POST /v1/briefs/{id}/drafts {"kind":"faq"}`.

Full reference: `GET /v1/openapi.yaml` (also in `docs/openapi.yaml`).

## Isolation

Every root record carries `project_id`; every read and write checks it.
Another project's ids answer `404`, the same as ids that do not exist.
Tokens cannot create tokens or projects. Provider keys (DataForSEO,
OpenRouter) are the instance's own and shared by all projects.
