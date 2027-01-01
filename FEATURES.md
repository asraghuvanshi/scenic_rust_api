# Scenic: planned features

Ideas and work for later. Nothing here is built yet. Tick an item when it is done.

## 1. Paid membership

Members can use the feed for free, but can open only a few full profiles. After
that, profiles are blurred until they buy a membership.

| | Free | Premium |
|---|---|---|
| Posts, likes and comments | Yes | Yes |
| Discover cards | Name, age and city; photo blurred once the free views are used | Everything clear |
| Full profiles | First 10 (to be decided) | Unlimited, with a fair daily limit to stop data copying |
| Someone who sent you an interest | Always visible | Always visible |
| Opening the same profile again | Does not use another view | Does not apply |

Blocking, reporting and deleting the account stay free for everyone.

### Step 1: view limit and blurring (needs no payment account)

- [ ] Save which profiles each member has opened; count each profile once
- [ ] Make the number of free views a setting, with a switch to turn the limit off
- [ ] Launch with the limit off, and turn it on when there are enough members
- [ ] Return an error code such as `VIEW_LIMIT_REACHED`, and the views left
- [ ] Blur on the server: send an already blurred photo and leave out the locked
      details. Blurring only in the app would still give away the clear photo
- [ ] Apply the same rule everywhere a photo appears: Discover, home suggestions,
      search, posts and comments
- [ ] App: blurred cards, "3 free profiles left", and a screen when none are left

### Step 2: memberships

- [ ] Plans (for example 1, 3 and 6 months) and prices
- [ ] Table of memberships: member, plan, where it was bought, start, end, status
- [ ] Membership belongs to the account, so it works wherever it was bought
- [ ] Handle renewals, cancellations, refunds and expiry
- [ ] App: membership screen, Restore Purchases, manage subscription
- [ ] Deleting the account: tell members that an Apple subscription must be
      cancelled separately

### Step 3: payments

| Where they pay | Use |
|---|---|
| iPhone app | Apple In-App Purchase |
| Website | Razorpay (UPI, cards, net banking) |
| Android app, later | Google Play Billing; check the options for India |

Razorpay inside the iPhone app is likely to be rejected, because unlocking
profiles is digital content. A membership bought on the website may work in the
app if the app also sells it through Apple. Check the store rules and fees again
before building.

- [ ] Apple: paid developer account, paid apps agreement, bank and tax forms
- [ ] Apple: check purchases on the server and receive Apple's notifications
- [ ] Razorpay: account with PAN, bank and business details
- [ ] Razorpay: create orders on the server, and check the signature of payments
      and webhooks; never trust the app or browser about a payment

### To decide

- How many free profile views, and whether some come back each day or month
- Plans and prices
- What else is premium: more interests a day, filters, who viewed you, chat

## 2. Other features

- [ ] Chat between connected members
- [ ] Push notifications: new interest, accepted interest, new message
- [ ] Partner preferences and Discover filters: age, religion, city, education
- [ ] Admin panel: reports, support messages, closing accounts
- [ ] Email support messages to the team; now they are only saved in `support_requests`
- [ ] Keep evidence from reports when the reported member deletes their account

## 3. Before launch

- [ ] Domain (`scenicmatrimony.com` was considered, not bought yet)
- [ ] Host the API and database, with HTTPS and backups
- [ ] Set the API address in the app's release build
- [ ] Verify the domain in Resend and set `EMAIL_FROM`
- [ ] Move photos to cloud storage (`STORAGE=r2` is ready)
- [ ] Allow only our own website in CORS (`src/routes.rs`)
- [ ] Give the iOS app its own bundle ID; it shares one with Yoyumm
- [ ] Lawyer review of the Privacy Policy and Terms; publish both on a web page
