import { useState } from "react";
import { Copy, Terminal } from "lucide-react";
import { Button } from "./ui/button";

const launch = String.raw`cargo run --manifest-path .\Cargo.toml`;
const commands = [launch, String.raw`${launch} -- .\path\to\file.rs`];

export default function QuickStart() {
  const [selection, setSelection] = useState(0);
  const [feedback, setFeedback] = useState("");

  async function copy() {
    try {
      await navigator.clipboard.writeText(commands[selection]);
      setFeedback("已复制");
    } catch {
      setFeedback("请选中命令并手动复制");
    }
  }

  return <div className="terminal">
    <div className="terminal-bar"><Terminal size={17} aria-hidden="true" /> PowerShell</div>
    <div className="options" role="group" aria-label="选择启动方式">
      {["启动编辑器", "打开指定文件"].map((label, index) =>
        <Button key={label} type="button" variant={selection === index ? "default" : "outline"}
          aria-pressed={selection === index}
          onClick={() => { setSelection(index); setFeedback(""); }}>{label}</Button>
      )}
    </div>
    <pre><code>{commands[selection]}</code></pre>
    <div className="copy-row"><Button type="button" variant="outline" onClick={copy}>
      <Copy size={16} aria-hidden="true" /> 复制命令
    </Button><span role="status">{feedback}</span></div>
  </div>;
}
