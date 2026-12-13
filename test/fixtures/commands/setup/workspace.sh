# A directory of two repositories beside the one the demonstration runs in: one whose layer
# is committed on its trunk, and one with no layer and a file nobody has committed.
mkdir -p ws/supervised ws/plain
( cd ws/supervised && git init -q . && git config user.email t@example.com && git config user.name Test \
  && "$MJ" init >/dev/null && "$MJ" update >/dev/null && git add -A && git commit -qm base )
( cd ws/plain && git init -q . && git config user.email t@example.com && git config user.name Test \
  && echo a > a && git add a && git commit -qm base && echo b > notes.txt )
