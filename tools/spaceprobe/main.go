// 用 Lute 自己的 render.Space0 生成对照用例。
//
// 输入一行一个 markdown 片段，输出每行「输入 → 输出」的 JSON，
// 供 rebec 的 space0 逐条比对。
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"

	"github.com/88250/lute/render"
)

type pair struct {
	In  string `json:"in"`
	Out string `json:"out"`
}

func main() {
	var pairs []pair
	scanner := bufio.NewScanner(os.Stdin)
	scanner.Buffer(make([]byte, 1<<20), 1<<20)
	for scanner.Scan() {
		line := scanner.Text()
		if line == "" {
			continue
		}
		pairs = append(pairs, pair{In: line, Out: render.Space0(line)})
	}
	if err := scanner.Err(); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	data, err := json.Marshal(pairs)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	fmt.Println(string(data))
}
