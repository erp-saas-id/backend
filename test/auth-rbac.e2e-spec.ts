import { Test, TestingModule } from '@nestjs/testing';
import { INestApplication } from '@nestjs/common';
import request from 'supertest';
import { PrismaClient } from '@prisma/client';
import { PrismaPg } from '@prisma/adapter-pg';
import { Pool } from 'pg';
import * as cookieParser from 'cookie-parser';
import { AppModule } from '../src/app.module';
import { HttpExceptionFilter } from '../src/common/filters/http-exception.filter';

describe('Authentication & RBAC (e2e)', () => {
  let app: INestApplication;
  let adminPrisma: PrismaClient;
  let adminPool: Pool;

  beforeAll(async () => {
    const moduleFixture: TestingModule = await Test.createTestingModule({
      imports: [AppModule],
    }).compile();

    app = moduleFixture.createNestApplication();
    const cookieParserFn = (cookieParser as any).default || cookieParser;
    app.use(cookieParserFn());
    app.useGlobalFilters(new HttpExceptionFilter());
    await app.init();

    // Initialize admin client to clean up database
    adminPool = new Pool({
      connectionString: process.env.MIGRATION_DATABASE_URL,
    });
    adminPrisma = new PrismaClient({ adapter: new PrismaPg(adminPool) });

    await adminPrisma.$executeRawUnsafe(
      `TRUNCATE TABLE accounts, user_roles, role_permissions, roles, users, tenants CASCADE;`,
    );
  });

  afterAll(async () => {
    await adminPrisma.$executeRawUnsafe(
      `TRUNCATE TABLE accounts, user_roles, role_permissions, roles, users, tenants CASCADE;`,
    );
    await adminPrisma.$disconnect();
    await adminPool.end();
    await app.close();
  });

  it('should successfully register a tenant, login, access protected routes, and logout', async () => {
    // 1. Register Tenant
    const registerResponse = await request(app.getHttpServer())
      .post('/auth/register')
      .send({
        tenantName: 'Acme Corp',
        tenantSlug: 'acme',
        adminName: 'Acme Admin',
        adminEmail: 'admin@acme.com',
        adminPassword: 'securepassword123',
      })
      .expect(201);

    expect(registerResponse.body.success).toBe(true);
    expect(registerResponse.body.data.slug).toBe('acme');
    expect(registerResponse.body.data.name).toBe('Acme Corp');

    // Verify default Chart of Accounts was seeded
    const tenantId = registerResponse.body.data.tenantId;
    const accounts = await adminPrisma.account.findMany({
      where: { tenantId },
    });
    expect(accounts.length).toBe(4);
    const codes = accounts.map((a) => a.code);
    expect(codes).toContain('1001'); // Kas
    expect(codes).toContain('1003'); // Persediaan

    // 2. Login
    const loginResponse = await request(app.getHttpServer())
      .post('/auth/login')
      .set('Host', 'acme.localhost')
      .send({
        email: 'admin@acme.com',
        password: 'securepassword123',
      })
      .expect(201);

    expect(loginResponse.body.success).toBe(true);
    expect(loginResponse.body.data.user.email).toBe('admin@acme.com');
    expect(loginResponse.body.data.user.roles).toContain('Owner');
    expect(loginResponse.body.data.user.permissions).toContain('inventory.create');

    const cookies = loginResponse.headers['set-cookie'];
    expect(cookies).toBeDefined();
    expect(cookies.some((c: string) => c.includes('access_token'))).toBe(true);
    expect(cookies.some((c: string) => c.includes('refresh_token'))).toBe(true);

    // 3. Access Route requiring Role 'Owner' (Success)
    const ownerRouteResponse = await request(app.getHttpServer())
      .get('/test-owner')
      .set('Host', 'acme.localhost')
      .set('Cookie', cookies)
      .expect(200);

    expect(ownerRouteResponse.body.success).toBe(true);
    expect(ownerRouteResponse.body.message).toBe('Owner access granted');

    // 4. Access Route requiring Permission 'inventory.create' (Success)
    const permRouteResponse = await request(app.getHttpServer())
      .get('/test-inventory-create')
      .set('Host', 'acme.localhost')
      .set('Cookie', cookies)
      .expect(200);

    expect(permRouteResponse.body.success).toBe(true);

    // 5. Access Route requiring non-existent Permission (Forbidden - 403)
    const deniedRouteResponse = await request(app.getHttpServer())
      .get('/test-denied')
      .set('Host', 'acme.localhost')
      .set('Cookie', cookies)
      .expect(403);

    expect(deniedRouteResponse.body.success).toBe(false);
    expect(deniedRouteResponse.body.message).toBe('Forbidden resource');

    // 6. Access protected route without credentials (Unauthorized - 401)
    const unauthenticatedResponse = await request(app.getHttpServer())
      .get('/test-owner')
      .set('Host', 'acme.localhost')
      .expect(401);

    expect(unauthenticatedResponse.body.success).toBe(false);
    expect(unauthenticatedResponse.body.message).toBe('Token akses tidak ditemukan.');

    // 7. Refresh token
    const refreshResponse = await request(app.getHttpServer())
      .post('/auth/refresh')
      .set('Host', 'acme.localhost')
      .set('Cookie', cookies)
      .expect(201);

    expect(refreshResponse.body.success).toBe(true);
    const newCookies = refreshResponse.headers['set-cookie'];
    expect(newCookies).toBeDefined();

    // 8. Logout
    const logoutResponse = await request(app.getHttpServer())
      .post('/auth/logout')
      .set('Host', 'acme.localhost')
      .set('Cookie', cookies)
      .expect(201);

    expect(logoutResponse.body.success).toBe(true);

    // 9. Access protected route after logout (Unauthorized - 401)
    const clearedCookies = logoutResponse.headers['set-cookie'];
    await request(app.getHttpServer())
      .get('/test-owner')
      .set('Host', 'acme.localhost')
      .set('Cookie', clearedCookies)
      .expect(401);
  });
});
