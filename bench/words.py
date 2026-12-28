w = {}
for i in range(1000000):
    k = f"k{i % 1000}"; w[k] = w.get(k, 0) + 1
print(w["k7"])
