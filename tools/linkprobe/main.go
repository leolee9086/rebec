// 用 Lute 自己的 IsValidLinkDest / GetLinkDest 生成对照数据。
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"

	"github.com/88250/lute"
)

type row struct {
	In      string `json:"in"`
	Valid   bool   `json:"valid"`
	Dest    string `json:"dest"`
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
		rows = append(rows, row{
			In:    line,
			Valid: engine.IsValidLinkDest(line),
			Dest:  engine.GetLinkDest(line),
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
