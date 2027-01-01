// Match the CPL piece table. The accepted solution uses a rope.
#include <algorithm>
#include <iostream>
#include <string>
#include <vector>

struct Text {
    std::vector<std::string> pieces;
    std::vector<int> starts{0}; // Includes the end of the text.

    void reindex() {
        starts = {0};
        for (const auto& piece : pieces)
            starts.push_back(starts.back() + piece.size());
    }

    int piece_at(int p) const {
        return std::upper_bound(starts.begin(), starts.end(), p) - starts.begin() - 1;
    }

    // Split at p and return the number of pieces to its left.
    int cut(int p) {
        int i = piece_at(p);
        if (starts[i] == p) return i;
        int k = p - starts[i];
        auto suffix = pieces[i].substr(k);
        pieces[i].resize(k);
        pieces.insert(pieces.begin() + i + 1, std::move(suffix));
        reindex();
        return i + 1;
    }

    std::string get(int p, int n) const {
        std::string result;
        for (int i = piece_at(p); starts[i] < p + n; ++i) {
            int from = std::max(p, starts[i]);
            int to = std::min(p + n, starts[i + 1]);
            result.append(pieces[i], from - starts[i], to - from);
        }
        return result;
    }
};

int main() {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    Text text;
    int cursor = 0, commands;
    std::cin >> commands;
    while (commands--) {
        std::string command;
        std::cin >> command;
        if (command == "Prev") {
            --cursor;
        } else if (command == "Next") {
            ++cursor;
        } else {
            int n;
            std::cin >> n;
            if (command == "Move") {
                cursor = n;
            } else if (command == "Insert") {
                std::string value, line;
                while (value.size() < static_cast<size_t>(n)) {
                    if (!std::getline(std::cin, line)) return 1;
                    value += line;
                }
                int i = text.cut(cursor);
                text.pieces.insert(text.pieces.begin() + i, std::move(value));
                text.reindex();
            } else if (command == "Delete") {
                int i = text.cut(cursor);
                int j = text.cut(cursor + n);
                for (; j > i; --j) text.pieces.erase(text.pieces.begin() + i);
                text.reindex();
            } else {
                std::cout << text.get(cursor, n) << '\n';
            }
        }
    }
}
