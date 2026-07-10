import { Body, Controller, Post, Req, Res, BadRequestException } from '@nestjs/common';
import * as express from 'express';
import { JwtService } from '@nestjs/jwt';
import { AuthService } from './auth.service';
import { RegisterTenantDto } from './dto/register-tenant.dto';
import { LoginDto } from './dto/login.dto';
import { TenantContext } from '../../common/tenant/tenant-context';

@Controller('auth')
export class AuthController {
  constructor(
    private readonly authService: AuthService,
    private readonly jwtService: JwtService,
  ) {}

  @Post('register')
  async register(@Body() dto: RegisterTenantDto) {
    const result = await this.authService.register(dto);
    return {
      success: true,
      message: 'Registrasi tenant berhasil.',
      data: result,
    };
  }

  @Post('login')
  async login(@Body() dto: LoginDto, @Res({ passthrough: true }) res: express.Response) {
    const tenantId = TenantContext.getTenantId();
    if (!tenantId) {
      throw new BadRequestException('Konteks tenant tidak ditemukan pada subdomain ini.');
    }

    const result = await this.authService.login(dto, tenantId);

    // Set HTTP-Only cookies for tokens
    res.cookie('access_token', result.accessToken, {
      httpOnly: true,
      secure: process.env.NODE_ENV === 'production',
      sameSite: 'lax',
      path: '/',
      maxAge: 15 * 60 * 1000, // 15 minutes
    });

    res.cookie('refresh_token', result.refreshToken, {
      httpOnly: true,
      secure: process.env.NODE_ENV === 'production',
      sameSite: 'lax',
      path: '/',
      maxAge: 7 * 24 * 60 * 60 * 1000, // 7 days
    });

    return {
      success: true,
      message: 'Login berhasil.',
      data: {
        user: result.user,
      },
    };
  }

  @Post('logout')
  async logout(@Req() req: express.Request, @Res({ passthrough: true }) res: express.Response) {
    const refreshToken = req.cookies?.['refresh_token'];

    if (refreshToken) {
      try {
        // Decode without verifying to retrieve userId even if token is expired
        const decoded = this.jwtService.decode(refreshToken) as any;
        if (decoded?.sub) {
          await this.authService.logout(decoded.sub, refreshToken);
        }
      } catch {}
    }

    // Clear cookies
    res.clearCookie('access_token', { path: '/' });
    res.clearCookie('refresh_token', { path: '/' });

    return {
      success: true,
      message: 'Logout berhasil.',
    };
  }

  @Post('refresh')
  async refresh(@Req() req: express.Request, @Res({ passthrough: true }) res: express.Response) {
    const refreshToken = req.cookies?.['refresh_token'];
    if (!refreshToken) {
      throw new BadRequestException('Refresh token tidak ditemukan di cookie.');
    }

    const result = await this.authService.refresh(refreshToken);

    // Update access_token cookie
    res.cookie('access_token', result.accessToken, {
      httpOnly: true,
      secure: process.env.NODE_ENV === 'production',
      sameSite: 'lax',
      path: '/',
      maxAge: 15 * 60 * 1000, // 15 minutes
    });

    return {
      success: true,
      message: 'Token berhasil diperbarui.',
    };
  }
}
