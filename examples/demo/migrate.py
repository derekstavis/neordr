import sqlite3

db = sqlite3.connect(":memory:")
db.execute("CREATE TABLE users (email TEXT)")
db.execute("INSERT INTO users VALUES ('dev@example.org')")
print("users · 1 row before migration")
input()
db.execute("CREATE UNIQUE INDEX by_email ON users(email)")
assert db.execute("SELECT count(*) FROM users").fetchone() == (1,)
print("✓ created index by_email")
print("✓ 1 row preserved")
input()
