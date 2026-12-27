-- Schema 001 fixes the list of trouble codes. Distinguish an unknown cost from
-- a request for credit. Neither can retry by itself.
ALTER TABLE work ADD COLUMN billing_unknown INTEGER NOT NULL DEFAULT 0
    CHECK (billing_unknown = 0 OR (billing_unknown = 1 AND trouble IS 'no_credit'));
