#!/usr/bin/env python3
"""Show mixed scripts and color spans. Enable Bidirectional text first. Clears the viewport."""
print("\033[2J\033[H\033]2;Text layout   /   Hioke\007")
print("  \033[1;36mHioke\033[0m    Bidirectional text  \033[90m/   Linux\033[m\n")
print("  \033[1mMixed scripts\033[m\n")
print("  01    Hello שלום עולם (123)   /   مرحبا بالعالم")
print("  02    Terminal العربية 123.45 لغة   /   סוף")
print("  03    Build (שלום 42)  →  日本語   /   👩🏾‍💻")
print("  04    abc אָבִיב 2026 xyz")
print("\n  \033[1mContinuous shaping\033[m\n")
print("  05    Text   العربية    الع\033[38;2;244;137;87mرب\033[mية    الع\033[48;2;137;65;30mرب\033[mية")
print("  06    हिन्दी   বাংলা   ภาษาไทย   한글")
print("  07    Text   עברית   क्षि   🥑   你好世界")
print("\n  \033[32m❯\033[m ",end='',flush=True)
