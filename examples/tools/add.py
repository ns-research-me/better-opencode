import json
import sys

payload = json.load(sys.stdin)
args = payload["args"]
print(args["a"] + args["b"])
