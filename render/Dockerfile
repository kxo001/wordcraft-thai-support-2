# The runtime image for the report formatter. The wordcraft-cli binary is built by the
# `render-image` workflow (on the same Ubuntu release, so the C library matches) and copied in.
FROM ubuntu:24.04
RUN apt-get update \
 && apt-get install -y --no-install-recommends python3 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --create-home --uid 10001 app
COPY wordcraft-cli /usr/local/bin/wordcraft-cli
COPY server.py index.html /app/
USER app
ENV WORDCRAFT_CLI=/usr/local/bin/wordcraft-cli
EXPOSE 10000
CMD ["python3", "-I", "/app/server.py"]
