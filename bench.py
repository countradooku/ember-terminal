#!/usr/bin/env python3
"""Compare PTY-to-cursor-report throughput in two real windows. No Python packages needed."""
import argparse, json, os, re, select, statistics, subprocess, sys, tempfile, time, tty

def worker(path, mib, runs):
    time.sleep(0.65)
    size = os.get_terminal_size(0)
    tty.setraw(0)
    def write(buf):
        view = memoryview(buf)
        while view:
            view = view[os.write(1, view):]
    def drain():
        write(b"\x1b[6n")
        reply = bytearray()
        while len(reply) < 128 and select.select([0], [], [], 5)[0]:
            reply += os.read(0, 64)
            if re.search(rb"\x1b\[\d+;\d+R", reply):
                return
        raise RuntimeError("no cursor report")
    cases = {
        "ascii": b"0123456789abcdef"*6+b"\r\n",
        "ansi": b"\x1b[1;36mINFO\x1b[0m  \x1b[32m200\x1b[0m GET /build/output   completed in \x1b[33m43.6 ms\x1b[0m  \x1b[38;2;122;180;222mworker-08\x1b[0m\r\n",
        "unicode": ("Rust  λ  世界  café  ⟶  日本語    "*3+"\r\n").encode(),
    }
    result = {"grid": list(size), "runs": {}, "rss_MiB": []}
    # PTY round trip is separate from bulk throughput and display latency.
    pings = []
    for i in range(220):
        start = time.perf_counter_ns()
        drain()
        if i >= 20:
            pings.append((time.perf_counter_ns()-start)/1000)
    result["cursor_report_us"] = dict(median=round(statistics.median(pings), 2),
                                      p95=round(sorted(pings)[189], 2))
    for key, line in cases.items():
        chunk = line*(65536//len(line))
        count = round(mib*1048576/len(chunk))
        samples = []
        for i in range(runs+1):
            write(b"\x1b[2J\x1b[H")
            drain()
            start = time.perf_counter()
            for _ in range(count):
                write(chunk)
            drain()
            dt = time.perf_counter()-start
            if i:
                samples.append(round(count*len(chunk)/1048576/dt, 2))
            with open(f"/proc/{os.getppid()}/status") as status:
                rss = int(re.search(r"VmRSS:\s*(\d+)",status.read())[1])
            result["rss_MiB"].append(round(rss/1024, 1))
        result["runs"][key]=samples
    with open(path,"w") as out:
        json.dump(result,out)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ember",default="./target/release/ember")
    parser.add_argument("--ghostty",default="ghostty")
    parser.add_argument("--mib",type=int,default=16)
    parser.add_argument("--runs",type=int,default=5)
    parser.add_argument("--only",choices=["ember","ghostty"])
    args=parser.parse_args()
    programs = {
      "ghostty":[args.ghostty,"--config-default-files=false","--gtk-single-instance=false",
                 "--window-padding-x=0","--window-padding-y=0","--window-width=120","--window-height=36","--font-family=Hack","--font-size=12",
                 "--scrollback-limit-lines=10000","--shell-integration=none"],
      "ember":[args.ember,"--no-config","--grid","120x36"]
    }
    with tempfile.TemporaryDirectory() as tmp:
        for name,cmd in programs.items():
            if args.only and args.only!=name:
                continue
            result = os.path.join(tmp,name+".json")
            env = dict(os.environ, XDG_CONFIG_HOME=tmp)
            try:
                subprocess.run(cmd+["-e",sys.executable,os.path.abspath(__file__),"worker",result,
                                    str(args.mib),str(args.runs)],check=True,timeout=300,env=env)
            finally:
                if os.path.exists(result+".error"):
                    with open(result+".error") as error:
                        raise RuntimeError(error.read())
            with open(result) as data:
                row=json.load(data)
            print(name, json.dumps(row),flush=True)
            if row["grid"] != [120,36]:
                raise RuntimeError("grid mismatch, use a larger display or a lower display scale")
            for key, vals in row["runs"].items():
                print(name,key,"median",statistics.median(vals),"MiB/s",flush=True)

if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="worker":
        try:
            worker(sys.argv[2],int(sys.argv[3]),int(sys.argv[4]))
        except Exception:
            import traceback
            with open(sys.argv[2]+".error","w") as error:
                traceback.print_exc(file=error)
            # Avoid an interactive wait-for-key after failure.
            sys.exit(0)
    else:
        main()
