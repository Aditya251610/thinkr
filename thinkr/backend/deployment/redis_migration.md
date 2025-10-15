# Redis Migration Plan for NeuralBus

Goal: provide a networked transport for NeuralBus so services running in separate processes (or hosts) can publish and subscribe to BusMessage events reliably using Redis Pub/Sub as the PoC transport.

Design overview
- Use Redis Pub/Sub for low-latency message delivery between services.
- Maintain existing in-process NeuralBus for same-process dispatch; allow an optional RedisTransport that bridges publishes to Redis and subscribes to channels to re-inject messages into the local BusController.

Channel naming
- Global channel: `thinkr:bus:global` — all services can publish serialized BusMessage JSON here.
- Service channels (optional): `thinkr:bus:svc:<service_name>` — for service-scoped messages or control topics.

Message schema
- Messages are JSON with these fields:
  - kind: string (e.g., "GoalUpdate", "ExecutionResult", "CognitiveEvent", "Control")
  - origin: string (service name)
  - payload: JSON value
  - timestamp: RFC3339 string (optional)

Delivery semantics
- Redis Pub/Sub is fire-and-forget; messages are delivered to connected subscribers only. For persistent needs, we can later integrate Redis streams or a durable queue.
- The RedisTransport will re-publish received messages into the local BusController, but must ignore messages that originated from the same process to avoid loops.

Configuration / env
- `REDIS_URL` (e.g., redis://127.0.0.1:6379)
- `NEURALBUS_REDIS_CHANNEL` (default `thinkr:bus:global`)
- `SERVICE_NAME` (service instance name to avoid self-loop)

PoC steps
1. Add `redis` (async) crate to workspace (e.g., `redis-async` or `redis` with Tokio support).
2. Implement a small RedisTransport module that:
   - connects to Redis
   - subscribes to the configured channel
   - spawns a background task that deserializes messages and calls BusController.publish locally
   - exposes `publish_via_redis(msg)` helper used by BusController.publish when configured
3. Wire one publisher (Planner) to publish via RedisTransport and one subscriber (Executor) to receive and re-inject into its local BusController. Test by starting them in separate processes.

PoC example (quickstart)

1) Start Redis (dev) with Docker:

```bash
docker run -d --name thinkr-redis -p 6379:6379 redis:7
```

2) Build planner with the redis feature enabled:

```bash
cd backend
cargo build -p planner-service --features "redis-transport"
```

3) In the Planner and Executor services, instantiate `RedisTransport::new(&REDIS_URL, &channel, &SERVICE_NAME).await` and either
  - Planner: call `redis_transport.publish(&msg).await` when publishing GoalUpdate (PoC)
  - Executor: run `redis_transport.subscribe_loop(|json| { tokio::spawn(async move { /* re-inject into local BusController */ }) }).await`

4) Run Planner and Executor in separate terminals and post a plan via the gateway. The Executor should receive and handle the GoalUpdate even if the Handler is in a different process.


Next steps / considerations
- For production semantics, consider Redis Streams or a message broker (NATS, Kafka) for persistence, replay, and consumer groups.
- Add retry/backoff logic for Redis connection failures and exponential reconnects.
- Add a small opt-in feature flag in the `neuralbus` crate: `redis-transport` to compile the transport only when desired.

PoC acceptance criteria
- Planner publishes a GoalUpdate; Executor running in a separate process receives the GoalUpdate (via Redis) and logs handling it.
- No duplicate re-injection loops.
