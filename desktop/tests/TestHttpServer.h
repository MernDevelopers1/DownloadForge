// Minimal HTTP/1.1 file server for desktop tests and the screenshot harness (POSIX only).
// Serves `size` bytes of a fixed pattern at any path on 127.0.0.1, answers HEAD, honours
// "Range: bytes=a-b" with 206, and sends 16 KiB every `chunkDelayMs` so downloads stay in flight.
#pragma once

#include <QString>
#include <algorithm>
#include <cctype>
#include <atomic>
#include <chrono>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#if defined(Q_OS_UNIX)
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

class ThrottledServer {
public:
    // Serves exactly `body` (instead of the generated pattern).
    ThrottledServer(const std::string& body, int chunkDelayMs) : ThrottledServer(body.size(), chunkDelayMs)
    {
        m_body = body;
    }
    ThrottledServer(size_t size, int chunkDelayMs) : m_size(size), m_delay(chunkDelayMs)
    {
        m_fd = ::socket(AF_INET, SOCK_STREAM, 0);
        int one = 1;
        ::setsockopt(m_fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
        sockaddr_in addr{};
        addr.sin_family = AF_INET;
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        addr.sin_port = 0;
        ::bind(m_fd, reinterpret_cast<sockaddr*>(&addr), sizeof(addr));
        ::listen(m_fd, 64);
        socklen_t len = sizeof(addr);
        ::getsockname(m_fd, reinterpret_cast<sockaddr*>(&addr), &len);
        m_port = ntohs(addr.sin_port);
        m_accept = std::thread([this] { acceptLoop(); });
    }
    ~ThrottledServer()
    {
        m_stop = true;
        ::shutdown(m_fd, SHUT_RDWR);
        ::close(m_fd);
        if (m_accept.joinable()) m_accept.join();
        std::lock_guard<std::mutex> g(m_mu);
        for (auto& t : m_workers) if (t.joinable()) t.join();
    }
    QString url(const QString& path) const { return QString("http://127.0.0.1:%1/%2").arg(m_port).arg(path); }
    void setDelay(int ms) { m_delay = ms; }

private:
    void acceptLoop()
    {
        while (!m_stop) {
            const int c = ::accept(m_fd, nullptr, nullptr);
            if (c < 0) return;
            std::lock_guard<std::mutex> g(m_mu);
            m_workers.emplace_back([this, c] { serve(c); });
        }
    }
    void serve(int c)
    {
        std::string req;
        char buf[4096];
        while (req.find("\r\n\r\n") == std::string::npos) {
            const ssize_t n = ::recv(c, buf, sizeof(buf), 0);
            if (n <= 0) { ::close(c); return; }
            req.append(buf, static_cast<size_t>(n));
        }
        const bool head = req.rfind("HEAD", 0) == 0;
        size_t from = 0, to = m_size - 1;
        bool partial = false;
        std::string lower = req;
        std::transform(lower.begin(), lower.end(), lower.begin(), [](unsigned char ch) { return static_cast<char>(std::tolower(ch)); });
        const auto r = lower.find("\r\nrange: bytes=");
        if (r != std::string::npos) {
            const size_t at = r + 15;
            const std::string spec = req.substr(at, req.find("\r\n", at) - at);
            const auto dash = spec.find('-');
            from = std::stoull(spec.substr(0, dash));
            if (dash + 1 < spec.size()) to = std::min<size_t>(std::stoull(spec.substr(dash + 1)), m_size - 1);
            partial = true;
        }
        const size_t len = to - from + 1;
        std::string hdr = partial ? "HTTP/1.1 206 Partial Content\r\n" : "HTTP/1.1 200 OK\r\n";
        hdr += "Content-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nETag: \"df-test\"\r\n";
        if (partial) hdr += "Content-Range: bytes " + std::to_string(from) + "-" + std::to_string(to) + "/" + std::to_string(m_size) + "\r\n";
        hdr += "Content-Length: " + std::to_string(len) + "\r\nConnection: close\r\n\r\n";
        ::send(c, hdr.data(), hdr.size(), MSG_NOSIGNAL);
        if (!head) {
            std::vector<char> chunk(16 * 1024);
            size_t sent = 0;
            while (sent < len && !m_stop) {
                const size_t n = std::min(chunk.size(), len - sent);
                for (size_t i = 0; i < n; ++i) {
                    const size_t at = from + sent + i;
                    chunk[i] = m_body.empty() ? static_cast<char>(at % 251) : m_body[at];
                }
                if (::send(c, chunk.data(), n, MSG_NOSIGNAL) <= 0) break;
                sent += n;
                std::this_thread::sleep_for(std::chrono::milliseconds(m_delay.load()));
            }
        }
        ::close(c);
    }
    size_t m_size;
    std::string m_body;
    std::atomic<int> m_delay;
    int m_fd{-1};
    quint16 m_port{0};
    std::atomic<bool> m_stop{false};
    std::thread m_accept;
    std::mutex m_mu;
    std::vector<std::thread> m_workers;
};
#endif
