# Scenic — Dating for Working Professionals

> **Busy careers, serious intentions.**
> Scenic is a dating app for people with full-time jobs who want a real
> relationship, which can lead to marriage. It is built around their time,
> privacy and goals.

This repository holds the **backend API**, written in Rust (Axum + SQLx + PostgreSQL).

---

## 1. Why Scenic is different

Most dating apps assume you have unlimited time to swipe. Matrimony apps
assume your family is in charge. Working professionals fit neither. Scenic is
built around **five ideas**:

| # | Idea | What it means in the app |
|---|------|--------------------------|
| 1 | **Verified professionals only** | Every member verifies a work email or professional profile. No anonymous accounts. |
| 2 | **Respect for time** | Matching is based on schedules, there are a few curated matches a day, and short "coffee-break" dates. No endless swiping. |
| 3 | **Privacy from colleagues** | You are automatically hidden from people at your own company, and you choose who sees your employer. |
| 4 | **Clear intent** | Everyone states what they want (serious relationship → marriage), so nobody wastes time. |
| 5 | **Anti-ghosting culture** | Conversations have gentle deadlines, and people who reply get rewarded. |

---

## 2. Feature list

Each feature is tagged with its release phase: **[MVP]**, **[v2]** or **[v3]**.

### 2.1 Onboarding & verification
- **[MVP]** Sign up with email/phone + password, with a JWT session.
- **[MVP]** **Work email verification**: OTP sent to the company email. The domain is
  stored (e.g. `infosys.com`) for colleague-hiding. The work email itself is never shown.
- **[MVP]** Photo verification (selfie pose check) → "Verified" badge.
- **[v2]** LinkedIn / professional-profile verification as an alternative to work email.
- **[v2]** Government ID verification (optional, unlocks "ID Verified" badge).
- **[v2]** Freelancers / founders / self-employed: verify through a business website,
  GST number or portfolio.

### 2.2 Professional profile
- **[MVP]** Basics: name, age, gender, city, height, photos (3–6), short bio.
- **[MVP]** **Career card**: job title, industry, company (shown / hidden / "Top MNC"),
  experience level, education.
- **[MVP]** **Relationship intent**: `serious_relationship`, `marriage_in_1_2_years`,
  `marriage_asap`, `figuring_it_out`.
- **[MVP]** **Work style**: WFH / hybrid / office, shift (day / night / rotational),
  typical working hours.
- **[v2]** **Work-life values**: career ambition, relocation openness, views on both
  partners working, plans for kids, preferred city to settle in.
- **[v2]** Prompts written for professionals, e.g. *"My ideal Sunday after a crazy week…"*,
  *"A work win I'm proud of…"*.
- **[v2]** Voice intro (30 sec).
- **[v3]** Optional family details section (for users with marriage intent).

### 2.3 Privacy controls (core differentiator)
- **[MVP]** **Colleague shield**: auto-hide from users with the same work-email domain.
- **[MVP]** Block specific companies (e.g. a previous employer or a client).
- **[MVP]** Company visibility: show name / show industry only / hide.
- **[v2]** **Incognito mode**: only people you like can see you.
- **[v2]** Blur photos until you match.
- **[v2]** Hide from contacts (upload hashed phone numbers).

### 2.4 Matching & discovery
- **[MVP]** **Daily curated matches**: 5–10 profiles a day instead of endless swiping.
- **[MVP]** Like / pass / **"Coffee?"** (a super-like that includes a note).
- **[MVP]** Filters: age, distance, city, intent, industry, education, work style.
- **[MVP]** Intent compatibility: users whose intents conflict are never matched.
- **[v2]** **Schedule match**: compares available time slots (e.g. a night-shift worker
  with another night-shift worker) and uses them for ranking.
- **[v2]** **Commute / office-area match**: matches near your office *or* your home,
  depending on the time of day.
- **[v2]** **Business travel mode**: temporarily match in a city you're visiting.
- **[v3]** Compatibility score based on values, lifestyle and intent (explainable:
  "You both want to settle in Bangalore and value work-life balance").

### 2.5 Conversations (anti-ghosting)
- **[MVP]** Real-time chat after a mutual match (text, emojis, photos).
- **[MVP]** **48-hour first-message window**: the match expires if neither side writes.
- **[MVP]** **Graceful close**: a one-tap polite "I don't think we're a match" message
  instead of ghosting.
- **[v2]** **Reply-rate badge**: "Usually replies within a day".
- **[v2]** **Do-not-disturb hours**: no notifications during your work hours.
- **[v2]** Voice notes and a 15-minute **video intro call** inside the app (no number sharing).
- **[v3]** AI conversation starters based on both profiles.

### 2.6 Date planning (built for busy schedules)
- **[v2]** **Propose a date** with date types:
  Coffee break (30 min), lunch hour, after-work drinks, weekend plan.
- **[v2]** Shared availability picker that suggests overlapping free slots.
- **[v2]** **Midpoint venue suggestions** between both offices or homes.
- **[v2]** Calendar sync (Google / Outlook): adds confirmed dates with a private title.
- **[v3]** Partner cafés / restaurants with offers for Scenic dates.

### 2.7 Safety & trust
- **[MVP]** Report and block users, with reasons.
- **[MVP]** Content moderation queue (admin).
- **[v2]** **Date check-in**: share date details with a trusted contact, with an
  "I'm safe" ping.
- **[v2]** Auto-flag of harmful messages before they are delivered.
- **[v2]** Verified-only mode: interact only with verified users.

### 2.8 Community & events
- **[v3]** **Professional mixers**: small curated offline events by city and industry.
- **[v3]** Interest circles (running, books, startups, travel) that form the basis for
  group activities.

### 2.9 Monetization
- **[MVP]** Free tier: daily matches, chat, basic filters.
- **[v2]** **Scenic Plus**: more daily matches, see who liked you, advanced filters,
  incognito, travel mode.
- **[v2]** **Scenic Executive**: priority verification, profile review, extra
  "Coffee?" likes, event access.
- **[v2]** One-time boosts.

### 2.10 Admin & analytics
- **[MVP]** Admin: review verifications, reports and photos; ban or suspend users.
- **[v2]** Dashboard: signups, verification rate, match rate, reply rate, DAU/MAU.

---

## 3. Release roadmap

| Phase | Goal | Contents |
|-------|------|----------|
| **MVP** | Launch in 1–2 cities and prove that people match | Auth, work-email verification, profile + career card, intent, colleague shield, daily matches, like/pass, chat with 48 h window, report/block, basic admin |
| **v2** | Retention & revenue | Schedule/commute matching, date planning, calendar sync, video intro, incognito, subscriptions, safety check-in |
| **v3** | Network effects | Compatibility score, events, interest circles, partner venues, AI starters |

---

## 4. Tech stack

| Layer | Choice |
|-------|--------|
| Language | Rust (stable) |
| Web framework | Axum |
| Database | PostgreSQL + SQLx (compile-time checked queries, migrations) |
| Auth | JWT (access + refresh tokens), Argon2 password hashing |
| Real-time chat | WebSockets (Axum) + Redis pub/sub |
| Cache / rate-limit / OTP | Redis |
| File storage | S3-compatible (photos, voice notes) |
| Background jobs | Tokio tasks / job queue (daily match generation, match expiry) |
| Email / SMS | Pluggable provider (OTP, notifications) |
| Push notifications | FCM / APNs |

---

## 5. Data model (overview)

```
users                 id, email, phone, password_hash, status, created_at
work_verifications    user_id, work_email_domain, method, status, verified_at
profiles              user_id, full_name, gender, dob, city, height, bio,
                      intent, job_title, industry, company_name,
                      company_visibility, experience_level, education,
                      work_mode, shift_type, work_start, work_end
profile_photos        id, user_id, url, position, is_verified
preferences           user_id, age_min, age_max, max_distance_km, intents[],
                      industries[], cities[]
blocked_companies     user_id, domain
daily_matches         user_id, candidate_id, date, score, action
likes                 from_user, to_user, kind (like | coffee), note, created_at
matches               id, user_a, user_b, created_at, expires_at, status
messages              id, match_id, sender_id, body, kind, created_at, read_at
reports               id, reporter_id, reported_id, reason, details, status
blocks                user_id, blocked_user_id
date_plans (v2)       id, match_id, type, proposed_slots, venue, status
subscriptions (v2)    user_id, plan, starts_at, ends_at, status
```

Dummy data for development: `cargo run --example seed` loads 20 members
(12 men, 8 women, mostly around Chandigarh), 30 posts with photos, likes and
comments. Every seed account ends in `@seed.scenic.test` and uses the password
`Seed@12345`. Re-running it replaces only the seed data. The data lives in
`seeds/dev_seed.sql` and the photos in `seeds/photos/`.

Postman collection for signup: `postman/scenic_signup.postman_collection.json`.

---

## 6. API endpoints (MVP)

```
GET    /health

# Auth
POST   /api/auth/signup                 step 1: account (returns token, emails an OTP)
POST   /api/auth/login
POST   /api/auth/refresh               { refresh_token } -> new access + refresh token
POST   /api/auth/logout                { refresh_token }
GET    /api/auth/me                    (needs the token) -> { user_id, email, progress }

# Email OTP (needs the token)
POST   /api/auth/email/verify-otp       step 2: { otp }
POST   /api/auth/email/send-otp         resend code (60 s apart, max 5 an hour)

# Forgot password (no token needed)
POST   /api/auth/password/forgot        { email }  -> emails a reset code (same answer if no account)
POST   /api/auth/password/resend-otp    { email }  -> same as forgot (60 s apart, max 5 an hour)
POST   /api/auth/password/verify-otp    { email, otp } -> { reset_token } valid 15 min, single use
POST   /api/auth/password/reset         { reset_token, new_password } -> logs out every device

# Settings (need the token)
POST   /api/account/password            { current_password, new_password } -> new tokens; other devices are logged out
POST   /api/account/delete              { password } -> deletes the account, its data and its photos for good
POST   /api/support                     { topic, message }; topic: account | profile | interests | safety | bug | other

# Lists for the profile form (no token needed)
GET    /api/meta/professions?q=doc      -> { categories: [{ category, professions: [{ id, name }] }], allow_custom }
GET    /api/meta/options                -> every fixed dropdown as [{ value, label }]

# Signup step 3 (needs the token and a verified email): whole profile in one call
PUT    /api/signup/profile              { basics, location, career and matrimony fields }
                                        profession: profession_id from the list, or
                                        profession_other when it is not listed (exactly one)

# Location, suggestions, profiles (need a completed profile, except location)
GET    /api/profile                     -> your saved profile, same fields as PUT (for the edit form)
PUT    /api/profile                     edit: the whole profile, same body as PUT /api/signup/profile
PUT    /api/profile/location            { latitude, longitude, city?, state?, country? }
GET    /api/suggestions?q=&page=0&limit=20 -> opposite gender, active, nearest first
                                        q searches name, city, state, profession, education
GET    /api/profiles/me                 -> your profile as others see it
GET    /api/profiles/me/photos          -> { photos: [{ id, url, thumb_url }] }, the first is the main photo
POST   /api/profiles/me/photos          multipart: one `photo` (JPEG, PNG, WebP; 8 MB), at most 6 in all
PUT    /api/profiles/me/photos/order    { photo_ids } every photo once, in the new order
DELETE /api/profiles/me/photos/{id}
GET    /api/profiles/{user_id}          -> never includes email, phone or exact location

# Interests (need a completed profile)
POST   /api/interests                   { user_id } -> asks to connect; connects at once if they already asked you
GET    /api/interests/received?cursor=  waiting for your answer
GET    /api/interests/sent?cursor=      pending, accepted and declined
GET    /api/interests/connected?cursor= accepted, whoever asked
POST   /api/interests/{id}/accept       (receiver only)
POST   /api/interests/{id}/decline      (receiver only)
DELETE /api/interests/{id}              withdraw, before it is answered (sender only)

# Blocking and reporting (need a completed profile)
GET    /api/blocks?cursor=              members you blocked
POST   /api/blocks                      { user_id }
DELETE /api/blocks/{user_id}            unblock
POST   /api/reports                     { user_id | post_id | comment_id, reason, details? }
                                        reasons: report_reason in /api/meta/options; `other` needs details

# Home feed (need a completed profile)
GET    /api/posts?q=&cursor=&limit=20&author_id=   -> everyone's posts, newest first
                                        q searches post text and author name, city, profession
POST   /api/posts                       multipart: body (text, optional) + up to 4 photos
GET    /api/posts/{id}
PATCH  /api/posts/{id}                  edit (author only), multipart; whatever is not sent stays as it is
                                        body: new text, empty removes it
                                        photos: new photos, added after the existing ones
                                        photo_order: to remove, replace or reorder. The final list:
                                        ids to keep and `new` per upload, e.g. <id1>,new,<id3>
DELETE /api/posts/{id}                  (author only)
PUT    /api/posts/{id}/like             DELETE /api/posts/{id}/like
GET    /api/posts/{id}/comments?cursor= POST /api/posts/{id}/comments { body }
DELETE /api/posts/{id}/comments/{comment_id}   (comment or post author)
GET    /uploads/<folder>/<file>         uploaded photos, only with STORAGE=local

# Verification
POST   /api/verify/work-email          { work_email }  -> sends OTP
POST   /api/verify/work-email/confirm  { otp }
POST   /api/verify/selfie              (multipart)

# Profile
GET    /api/profiles/me
PUT    /api/profiles/me
GET    /api/profiles/{user_id}

# Preferences & privacy
GET    /api/preferences
PUT    /api/preferences
GET    /api/privacy/blocked-companies
POST   /api/privacy/blocked-companies  { domain }
DELETE /api/privacy/blocked-companies/{domain}

# Discovery
GET    /api/discover/daily             -> today's curated profiles
POST   /api/likes                      { to_user, kind, note? }
POST   /api/passes                     { to_user }

# Matches & chat
GET    /api/matches
POST   /api/matches/{id}/close         -> graceful close
GET    /api/matches/{id}/messages
POST   /api/matches/{id}/messages
GET    /ws/chat                        (WebSocket)

# Admin
GET    /api/admin/reports
POST   /api/admin/users/{id}/ban
GET    /api/admin/verifications
```

### Interests

- Opposite gender only, like suggestions. 20 a day, counting withdrawn ones.
- After a decline the sender cannot ask again; the one who declined still can.
- After withdrawing, the same member can be asked again after 3 days.

Suggestions, profiles and interest lists include `interest_id` and
`interest_state`, which tells the app what to show:

| `interest_state` | Show |
|---|---|
| `none` | Send interest |
| `sent` | Pending, with Withdraw |
| `received` | Accept and Decline |
| `connected` | Connected |
| `declined` | They declined; sending is not possible |

### Blocking and reporting

Blocking hides two members from each other everywhere: suggestions, profiles,
posts, comments and interests. Pending and accepted interests between them
end, and unblocking does not bring them back. Nobody is told they were blocked.

Until there is an admin screen, review reports in the database. Apple expects
objectionable content to be dealt with promptly, so check them daily:

```sql
SELECT r.created_at, r.reason, r.details, r.target_type, r.target_id, r.reported_text,
       p.full_name AS reported, r.reported_user_id
FROM reports r JOIN profiles p ON p.user_id = r.reported_user_id
WHERE r.status = 'open' ORDER BY r.created_at;
```

Then set `status` to `actioned` or `dismissed`. A reported post's photos are
not kept if its author deletes the post.

### Rate limits

Over the limit, the API answers `RATE_LIMITED` with `data.retry_after_seconds`.

| Action | Limit |
|---|---|
| Wrong passwords | 5 per account from one address, 50 per account in all, 100 per address, each in 15 minutes. A correct login does not count |
| Signup | 30 an hour per address |
| Messages to support | 5 an hour per member |
| Forgot password | 1 a minute and 5 an hour per email, 30 an hour per address |

Counts are in memory: they reset on restart and are per server. Behind a proxy
or load balancer set `TRUST_PROXY=true`, otherwise every user shares the
proxy's address. Leave it off when the API is reachable directly.

`/api/auth/password/verify-otp` answers `INVALID_OTP` for every code that does
not work, without `attempts_left`, so it does not reveal who has an account.

### Photos

Every upload is re-encoded to JPEG in two sizes (1280 px and a 400 px
thumbnail), which also removes its metadata, including GPS position. HEIC is
not accepted: the app converts to JPEG first.

A photo URL is either a full URL or, with `STORAGE=local`, a path to append to
the API base URL. Do not store these URLs: on R2, signed ones stop working
after an hour.

| `STORAGE` | Post photos | Profile photos |
|---|---|---|
| `local` (default) | `UPLOAD_DIR`, served at `/uploads` | same |
| `r2` | `R2_PUBLIC_BUCKET`, through `R2_PUBLIC_URL` | `R2_PRIVATE_BUCKET`, signed links valid 1 hour |

Switching `STORAGE` does not move photos that are already saved.

### Response format

Every response, success or failure, has the same shape. The HTTP status matches `status_code`.

```json
{ "success": true,  "status_code": 200, "message": "Logged in successfully", "error_code": null, "data": { ... } }
{ "success": false, "status_code": 401, "message": "Your session has expired, please log in again", "error_code": "TOKEN_EXPIRED", "data": null }
```

The app should act on `error_code`, and show `message` to the user:

| error_code | HTTP | App action |
|---|---|---|
| `VALIDATION_ERROR`, `INVALID_JSON`, `PAYLOAD_TOO_LARGE`, `UNSUPPORTED_MEDIA_TYPE` | 422, 400, 413, 415 | Show `message` as a toast |
| `INVALID_CREDENTIALS` | 401 | Toast on the login screen; never refresh or log out |
| `TOKEN_EXPIRED` | 401 | Call `/api/auth/refresh`, then retry the request once |
| `SESSION_EXPIRED` | 401 | Refresh failed: clear tokens, go to login |
| `TOKEN_MISSING`, `TOKEN_INVALID`, `ACCOUNT_NOT_FOUND` | 401 | Clear the token, go to login |
| `EMAIL_NOT_VERIFIED` | 403 | Go to the code screen |
| `EMAIL_TAKEN`, `PHONE_TAKEN`, `EMAIL_ALREADY_VERIFIED` | 409 | Toast |
| `ALREADY_CONNECTED`, `INTEREST_EXISTS`, `INTEREST_CLOSED` | 409 | Toast, then reload the profile or list |
| `INVALID_OTP` | 400 | Toast; `data.attempts_left` |
| `OTP_EXPIRED` | 400 | Toast, enable "resend code" |
| `RESET_TOKEN_INVALID` | 400 | Reset took too long: back to the forgot-password screen |
| `NOT_FOUND`, `METHOD_NOT_ALLOWED` | 404, 405 | Toast (app bug: log it) |
| `RATE_LIMITED` | 429 | Toast; retry after `data.retry_after_seconds` |
| `REQUEST_TIMEOUT`, `SERVICE_UNAVAILABLE`, `INTERNAL_ERROR` | 408, 503, 500 | "Something went wrong" with a Retry button |

No response (network error) should be handled like `SERVICE_UNAVAILABLE`.

---

## 7. Project structure (planned)

```
src/
├── main.rs            # Startup: config, DB pool, router, server
├── config.rs          # Settings from .env
├── state.rs           # Shared state (DB pool, Redis, config)
├── error.rs           # App error -> JSON response
├── routes.rs          # All routes
├── handlers/          # auth, verify, profile, preferences, privacy,
│                      # discover, likes, matches, chat, reports, admin
├── models/            # DB rows + request/response structs
├── services/          # Business logic: matching, verification, expiry
├── middleware/        # Auth extractor, admin guard, rate limiting
├── jobs/              # Daily match generation, match expiry
└── utils/             # jwt, password, otp
migrations/            # SQL migrations
```

---

## 8. Running locally

```bash
# 1. Start PostgreSQL and create the database
brew services start postgresql@18
createdb scenic_db

# 2. Copy the env file and set DATABASE_URL for your machine
cp .env.example .env

# 3. Run the server
cargo run

# 4. Check it is alive
curl -i localhost:8080/health
# 200 {"status":"ok","version":"0.1.0","uptime_seconds":3,"database":"up"}
# 503 {"status":"degraded",...,"database":"down"} if PostgreSQL is not reachable
```

---

## 9. Success metrics to track

- Verification completion rate (target > 70% of signups)
- Match → first message rate (anti-ghosting goal > 60%)
- First message → date proposed rate
- Day-7 / Day-30 retention
- Free → paid conversion
