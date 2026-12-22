ALTER TABLE trades MODIFY SETTING max_parts_in_total = 1000;
ALTER TABLE trades RESET SETTING max_parts_in_total;
-- housemartin:irreversible
