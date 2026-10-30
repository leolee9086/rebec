// 用 Lute 的 Md2HTML 生成对照输出。
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"

	"github.com/88250/lute"
)

type row struct {
	In   string `json:"in"`
	Html string `json:"html"`
}

func main() {
	engine := lute.New()
	var rows []row
	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 1<<20), 1<<20)
	for scanner.Scan() {
		line := scanner.Text()
		if line == "" {
			continue
		}
		// 输入里的 \n 是字面量，转成真正的换行
		md := unescape(line)
		rows = append(rows, row{In: md, Html: engine.Md2HTML(md)})
	}
	if err := scanner.Err(); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	data, err := json.Marshal(rows)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	fmt.Println(string(data))
}

// unescape 把字面量 \n 转成换行，\t 转成制表符。
func unescape(s string) string {
	out := make([]byte, 0, len(s))
	for i := 0; i < len(s); i++ {
		if s[i] == '\\' && i+1 < len(s) {
			switch s[i+1] {
			case 'n':
				out = append(out, '\n')
				i++
				continue
			case 't':
				out = append(out, '\t')
				i++
				continue
			}
		}
		out = append(out, s[i])
	}
	return string(out)
}
