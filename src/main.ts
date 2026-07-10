import { NestFactory } from '@nestjs/core';
import { ValidationPipe, HttpStatus } from '@nestjs/common';
import * as cookieParser from 'cookie-parser';
import { AppModule } from './app.module';
import { HttpExceptionFilter } from './common/filters/http-exception.filter';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);

  // Enable parsing of cookies
  const cookieParserFn = (cookieParser as any).default || cookieParser;
  app.use(cookieParserFn());

  // Use global exception filter for API contract standardization
  app.useGlobalFilters(new HttpExceptionFilter());

  // Use global validation pipe with status 422 for input validation errors
  app.useGlobalPipes(
    new ValidationPipe({
      whitelist: true,
      transform: true,
      errorHttpStatusCode: HttpStatus.UNPROCESSABLE_ENTITY,
    }),
  );

  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
