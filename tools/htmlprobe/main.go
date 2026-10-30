// 用 Lute 自己的 html 包生成转义/URL 编码的对照数据。
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"

	"github.com/88250/lute/html"
)

type row struct {
	In        string `json:"in"`
	Escaped   string `json:"escaped"`
	AttrVal   string `json:"attrVal"`
	Encoded   string `json:"encoded"`
	Decoded   string `json:"decoded"`
}

func main() {
	var rows []row
	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 1<<20), 1<<20)
	for scanner.Scan() {
		line := scanner.Text()
		if line == "" {
			continue
		}
		rows = append(rows, row{
			In:      line,
			Escaped: html.EscapeHTMLStr(line),
			AttrVal: html.EscapeAttrVal(line),
			Encoded: string(html.EncodeDestination([]byte(line))),
			Decoded: string(html.DecodeDestination([]byte(line))),
		})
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
