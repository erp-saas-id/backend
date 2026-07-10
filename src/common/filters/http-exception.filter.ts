import { ExceptionFilter, Catch, ArgumentsHost, HttpException } from '@nestjs/common';
import { Request, Response } from 'express';

@Catch(HttpException)
export class HttpExceptionFilter implements ExceptionFilter {
  catch(exception: HttpException, host: ArgumentsHost) {
    const ctx = host.switchToHttp();
    const response = ctx.getResponse<Response>();
    const request = ctx.getRequest<Request>();
    const status = exception.getStatus();
    const exceptionResponse = exception.getResponse() as any;

    let message = exception.message;
    let errors: { field: string; message: string }[] | null = null;

    // Handle class-validator validation errors (usually 400 or 422 statuses)
    if (
      exceptionResponse &&
      typeof exceptionResponse === 'object' &&
      Array.isArray(exceptionResponse.message)
    ) {
      message = 'Validation failed';
      errors = exceptionResponse.message.map((msg: string) => {
        // Extract the field name as the first word of the message
        const firstWord = msg.split(' ')[0] || 'field';
        return {
          field: firstWord,
          message: msg,
        };
      });
    } else if (exceptionResponse && typeof exceptionResponse === 'object') {
      message = exceptionResponse.message || exception.message;
    }

    response.status(status).json({
      success: false,
      message,
      errors,
      timestamp: new Date().toISOString(),
      path: request.url,
    });
  }
}
