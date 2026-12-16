# Scripted review with a real regression check.
def slug(title):
    return "-".join(title.lower().split())


print("You › Check whitespace in slugs.")
input()
assert slug("  Hello   World  ") == "hello-world"
print("Agent › Extra spaces collapse correctly.")
print("✓ regression check passed")
input()
