import statistics,json
r=json.load(open('benchmark-results.json'))
r2=json.load(open('benchmark-reverse.json'))
print('  \033[1mPTY throughput\033[0m    \033[90m120 × 36  ·  14 runs  ·  MiB/s\033[0m\n')
for key in ['ascii','ansi','unicode']:
 print('  \033[1m'+key.upper()+'\033[0m')
 for app,color in [('hioke',36),('ghostty',34)]:
  speed=statistics.median(r[app]['runs'][key]+r2[app]['runs'][key])
  print('  %-8s  \033[%dm%-30s\033[0m %6.2f'%(app.capitalize(),color,'█'*round(speed/6),speed))
 print()
print('  \033[90m'+'─'*48+'\033[0m')
print('  \033[1mCursor report round trip\033[0m \033[90m· medians\033[0m')
for app in ['hioke','ghostty']:
 print('  %-8s  %6.2f  %6.2f µs'%(app.capitalize(),r[app]['cursor_report_us']['median'],r2[app]['cursor_report_us']['median']))
print()
