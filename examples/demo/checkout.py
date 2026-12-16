def total(items, discount):
    subtotal = sum(items)
    return max(0, subtotal - discount)


if __name__ == "__main__":
    print("checkout · running tests")
    assert total([24, 16], 5) == 35
    print("✓ applies a coupon")
    input()
    assert total([12], 20) == 0
    print("✓ caps discount at subtotal")
    print("2 passed")
    input()
