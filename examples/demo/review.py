"""Scripted conversation, real regression check. No agent account needed."""
from checkout import total

print("You › What if a $20 coupon is used on a $12 order?")
input()
assert total([12], 20) == 0
print("Agent › The total stops at $0. I checked that case in checkout.py.")
print("✓ regression check passed")
input()
