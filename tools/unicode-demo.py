"""Display a Unicode sample. Clears the viewport."""
print("\x1b]2;Text  /  Ember\x07\x1b[2J\x1b[H")
print("  \x1b[1;36mEmber\x1b[0m    Font rendering   \x1b[90m/   Unicode\x1b[0m\n")
print("  \x1b[1mColor emoji\x1b[0m\n")
for row in ["😃 🚀 🍎 👩🏾‍💻 🇷🇴 🌈 ❤️ 1️⃣ 👨‍👩‍👧‍👦","🥑 🫠 🐈 🐳 🔥 🧑‍🚀 🏳️‍🌈 💻 ⚡"]:
 print('  '+'   '.join(row.split())+'\n')
print("  \x1b[1mCell alignment\x1b[0m\n")
for w in ["क्षि","한","שָׁ ","கீ ","☕︎ ","☕","日","👩🏾‍💻"]:
 print("  \x1b[90m│\x1b[0m"+w+"\x1b[90m│\x1b[0m  "+' '.join('U+%04X'%ord(c) for c in w.strip()))
print("\n  देवनागरी   हिन्दी   বাংলা   ภาษาไทย   한글   Ελληνικά")
print("  A👩🏾‍💻Bक्षिC☕︎D☕E👨‍👩‍👧‍👦F  á ë x̲ à̄  é é  ✅  ❤️  ❤  ⌚︎⌚")
print("  \x1b[36mأَبْجَدِيَّة\x1b[0m    اَلْعَرَبِيَّةُ     你好世界    မြန်မာ",flush=True)
