-- Signup steps 2-5 are now one request, so signup has two steps:
-- 1 = account created, 2 = profile saved (account is 'active').

ALTER TABLE users DROP CONSTRAINT users_completed_step_check;

-- Finished accounts (5) become 2. Anyone part-way through the old steps
-- (2-4) goes back to 1 and sends the full profile once; what they already
-- saved is overwritten by that request.
UPDATE users SET completed_step = CASE WHEN completed_step >= 5 THEN 2 ELSE 1 END;

ALTER TABLE users
    ADD CONSTRAINT users_completed_step_check CHECK (completed_step BETWEEN 1 AND 2);
